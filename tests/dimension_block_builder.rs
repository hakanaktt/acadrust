//! Dimensions a caller adds get the graphics block and the association ACAD
//! writes for them (#1491): per type the block's entity counts, ByBlock
//! colours and definition points on `Defpoints`, the anonymous flag, and the
//! DIMASSOC under `ACAD_DIMASSOC` with its point references and reactors,
//! after a round trip through the DWG writer and reader.

use std::collections::BTreeMap;
use std::io::Cursor;

use acadrust::entities::{
    Arc, Circle, Dimension, DimensionAligned, DimensionAngular2Ln, DimensionAngular3Pt,
    DimensionDiameter,
    DimensionLinear, DimensionRadius, EntityType, Line,
};
use acadrust::objects::{AssociativeData, DimensionOsnap, ObjectType};
use acadrust::types::{Color, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, Entity};

fn point(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

/// A drawing whose Standard style places text as the dimensions the issue
/// measured: on the dimension line, horizontal.
fn drawing() -> CadDocument {
    let mut doc = CadDocument::new();
    let style = doc.dim_styles.get_mut("Standard").unwrap();
    style.dimtad = 0;
    style.dimtih = true;
    style.dimtoh = true;
    style.dimasz = 2.5;
    style.dimtxt = 2.5;
    style.dimcen = 2.5;
    doc
}

fn add(doc: &mut CadDocument, entity: EntityType) -> Handle {
    doc.add_entity(entity).unwrap()
}

fn add_line(doc: &mut CadDocument, start: Vector3, end: Vector3) -> Handle {
    add(doc, EntityType::Line(Line::from_points(start, end)))
}

fn add_dimension(doc: &mut CadDocument, mut dimension: Dimension, text: Vector3) -> Handle {
    dimension.base_mut().text_middle_point = text;
    dimension.base_mut().text_user_positioned = true;
    add(doc, EntityType::Dimension(Box::new(dimension)))
}

/// Build, associate, write and read back; the dimension's handle survives.
fn round_trip(
    mut doc: CadDocument,
    dimension: Handle,
    links: &[(usize, Handle, DimensionOsnap)],
) -> CadDocument {
    doc.build_dimension_block(dimension).unwrap();
    for (slot, entity, osnap) in links {
        doc.associate_dimension_point(dimension, *slot, *entity, *osnap)
            .unwrap();
    }
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// The block's entity types and counts, after checking colours, layers and
/// the record's anonymous flag.
fn block_content(doc: &CadDocument, dimension: Handle) -> BTreeMap<&'static str, usize> {
    let Some(EntityType::Dimension(dim)) = doc.get_entity(dimension) else {
        panic!("dimension lost");
    };
    let name = &dim.base().block_name;
    assert!(name.starts_with("*D"), "block name {name}");
    let record = doc.block_records.get(name).unwrap();
    assert!(record.flags.anonymous, "the block record is anonymous");
    let mut counts = BTreeMap::new();
    for entity in doc.entities_in_block(name) {
        let common = entity.common();
        assert_eq!(common.color, Color::ByBlock, "{}", entity.entity_type());
        let is_point = matches!(entity, EntityType::Point(_));
        assert_eq!(common.layer == "Defpoints", is_point, "{}", entity.entity_type());
        *counts.entry(entity.entity_type()).or_insert(0) += 1;
    }
    counts
}

fn counts(pairs: &[(&'static str, usize)]) -> BTreeMap<&'static str, usize> {
    pairs.iter().copied().collect()
}

/// The DIMASSOC's associativity and per slot (osnap type, entity, parameter,
/// point), after checking its ownership and the entities' reactors.
type Slot = (usize, u8, Handle, f64, Vector3);

fn association(doc: &CadDocument, dimension: Handle) -> (i32, Vec<Slot>) {
    let dictionary = doc.extension_dictionary_handle(dimension).unwrap();
    let Some(ObjectType::Dictionary(d)) = doc.objects.get(&dictionary) else {
        panic!("no extension dictionary");
    };
    let handle = d.get("ACAD_DIMASSOC").unwrap();
    let Some(ObjectType::Associative(object)) = doc.objects.get(&handle) else {
        panic!("no DIMASSOC");
    };
    assert_eq!(object.owner, dictionary);
    assert_eq!(object.reactors, vec![dictionary]);
    let AssociativeData::DimensionAssociation(value) = &object.data else {
        panic!("not a dimension association");
    };
    assert_eq!(value.dimension, dimension);
    let mut slots = Vec::new();
    for (slot, references) in value.references.iter().enumerate() {
        for r in references {
            assert_eq!(r.class_name, "AcDbOsnapPointRef");
            assert_eq!((r.main_subent_type, r.main_gs_marker), (2, 0));
            assert_eq!(r.xrefs.len(), 1);
            let entity = r.xrefs[0];
            assert!(doc.get_entity(entity).unwrap().common().reactors.contains(&handle));
            slots.push((slot, r.osnap_type, entity, r.osnap_distance, r.osnap_point));
        }
    }
    (value.associativity, slots)
}

const UNSTORED: Vector3 = Vector3 { x: 0.0, y: 0.0, z: 2.0e50 };

#[test]
fn linear() {
    let mut doc = drawing();
    let line = add_line(&mut doc, point(0.0, 0.0), point(100.0, 0.0));
    let mut dim = DimensionLinear::horizontal(point(0.0, 0.0), point(100.0, 0.0));
    dim.definition_point = point(100.0, 20.0);
    let dimension = add_dimension(&mut doc, Dimension::Linear(dim), point(50.0, 20.0));
    let links = [(0, line, DimensionOsnap::Start), (1, line, DimensionOsnap::End)];
    let doc = round_trip(doc, dimension, &links);
    assert_eq!(
        block_content(&doc, dimension),
        counts(&[("LINE", 4), ("SOLID", 2), ("MTEXT", 1), ("POINT", 3)])
    );
    assert_eq!(
        association(&doc, dimension),
        (3, vec![(0, 13, line, 0.0, UNSTORED), (1, 1, line, 1.0, UNSTORED)])
    );
}

#[test]
fn linear_text_above_leaves_the_line_whole() {
    let mut doc = drawing();
    doc.dim_styles.get_mut("Standard").unwrap().dimtad = 1;
    let mut dim = DimensionLinear::horizontal(point(0.0, 0.0), point(100.0, 0.0));
    dim.definition_point = point(100.0, 20.0);
    let dimension = add(&mut doc, EntityType::Dimension(Box::new(Dimension::Linear(dim))));
    let doc = round_trip(doc, dimension, &[]);
    assert_eq!(
        block_content(&doc, dimension),
        counts(&[("LINE", 3), ("SOLID", 2), ("MTEXT", 1), ("POINT", 3)])
    );
}

#[test]
fn aligned() {
    let mut doc = drawing();
    let line = add_line(&mut doc, point(0.0, 0.0), point(60.0, 80.0));
    let mut dim = DimensionAligned::new(point(0.0, 0.0), point(60.0, 80.0));
    dim.set_offset(20.0);
    // The middle of the dimension line, which ends at the definition point.
    let text = dim.definition_point - point(30.0, 40.0);
    let dimension = add_dimension(&mut doc, Dimension::Aligned(dim), text);
    let links = [(0, line, DimensionOsnap::Start), (1, line, DimensionOsnap::End)];
    let doc = round_trip(doc, dimension, &links);
    assert_eq!(
        block_content(&doc, dimension),
        counts(&[("LINE", 4), ("SOLID", 2), ("MTEXT", 1), ("POINT", 3)])
    );
    assert_eq!(association(&doc, dimension).0, 3);
}

#[test]
fn angular_two_lines() {
    let mut doc = drawing();
    let first = add_line(&mut doc, point(0.0, 0.0), point(100.0, 0.0));
    let second = add_line(&mut doc, point(0.0, 0.0), point(70.0, 70.0));
    let mut dim =
        DimensionAngular2Ln::new(point(0.0, 0.0), point(100.0, 0.0), point(70.0, 70.0));
    let half = 22.5f64.to_radians();
    let on_arc = point(50.0 * half.cos(), 50.0 * half.sin());
    dim.dimension_arc = on_arc;
    let dimension = add_dimension(&mut doc, Dimension::Angular2Ln(dim), on_arc);
    let links = [
        (0, first, DimensionOsnap::Start),
        (1, first, DimensionOsnap::End),
        (2, second, DimensionOsnap::Start),
        (3, second, DimensionOsnap::End),
    ];
    let doc = round_trip(doc, dimension, &links);
    assert_eq!(
        block_content(&doc, dimension),
        counts(&[("ARC", 2), ("SOLID", 2), ("MTEXT", 1), ("POINT", 5)])
    );
    let (associativity, slots) = association(&doc, dimension);
    assert_eq!(associativity, 15);
    let modes: Vec<(usize, u8, Handle)> = slots.iter().map(|s| (s.0, s.1, s.2)).collect();
    assert_eq!(
        modes,
        vec![(0, 13, first), (1, 1, first), (2, 13, second), (3, 1, second)]
    );
}

/// A three-point angle (#1657): the arc between the rays through its points,
/// in the sector the arc point picks (more than half a turn outside the
/// smaller one), two arrows at its ends and the four definition points.
#[test]
fn angular_three_points() {
    // (arc point, the arc's start and end angle in degrees)
    for (arc_point, from, to) in [
        (point(5.0, 5.0), 0.0f64, 90.0f64),
        (point(-5.0, -5.0), 90.0, 360.0),
    ] {
        let mut doc = drawing();
        let mut dim =
            DimensionAngular3Pt::new(point(0.0, 0.0), point(10.0, 0.0), point(0.0, 10.0));
        dim.definition_point = arc_point;
        let dimension = add(&mut doc, EntityType::Dimension(Box::new(Dimension::Angular3Pt(dim))));
        let doc = round_trip(doc, dimension, &[]);
        let content = block_content(&doc, dimension);
        assert_eq!(content["SOLID"], 2, "{to}");
        assert_eq!(content["MTEXT"], 1, "{to}");
        assert_eq!(content["POINT"], 4, "{to}");
        let Some(EntityType::Dimension(dim)) = doc.get_entity(dimension) else {
            panic!("dimension lost");
        };
        // The arc (broken for the text) stops short of each closed arrow
        // by the arrow's length.
        let step = 2.5 / 50f64.sqrt();
        let same = |a: f64, b: f64| {
            (a - b).rem_euclid(std::f64::consts::TAU).min((b - a).rem_euclid(std::f64::consts::TAU))
                < 1e-6
        };
        let (mut starts, mut ends) = (Vec::new(), Vec::new());
        for entity in doc.entities_in_block(&dim.base().block_name) {
            if let EntityType::Arc(arc) = entity {
                assert!(arc.center.distance(&Vector3::ZERO) < 1e-9);
                assert!((arc.radius - 50f64.sqrt()).abs() < 1e-9);
                starts.push(arc.start_angle);
                ends.push(arc.end_angle);
            }
        }
        assert!(starts.iter().any(|a| same(*a, from.to_radians() + step)), "{to}: {starts:?}");
        assert!(ends.iter().any(|a| same(*a, to.to_radians() - step)), "{to}: {ends:?}");
    }
}

/// The arc point on Defpoints stands a third along the arc, and on the other
/// half when the text was moved to the first one (#1496).
#[test]
fn angular_arc_point() {
    // (text moved to this angle, the arc point's angle), degrees of a 45° arc
    for (text, expected) in [(None, 15.0f64), (Some(10.0f64), 30.0), (Some(-10.0), 30.0), (Some(35.0), 15.0)] {
        let mut doc = drawing();
        let mut two = DimensionAngular2Ln::new(point(0.0, 0.0), point(20.0, 0.0), point(12.0, 12.0));
        two.dimension_arc = point(9.0, 3.0);
        let mut three = DimensionAngular3Pt::new(point(0.0, 0.0), point(20.0, 0.0), point(12.0, 12.0));
        three.definition_point = point(9.0, 3.0);
        for mut dim in [Dimension::Angular2Ln(two), Dimension::Angular3Pt(three)] {
            if let Some(text) = text {
                let (sin, cos) = text.to_radians().sin_cos();
                dim.base_mut().text_middle_point = point(9.0 * cos, 9.0 * sin);
                dim.base_mut().text_user_positioned = true;
            }
            let dimension = add(&mut doc, EntityType::Dimension(Box::new(dim)));
            let name = doc.build_dimension_block(dimension).unwrap();
            let (sin, cos) = expected.to_radians().sin_cos();
            let at = point(cos, sin) * 90f64.sqrt();
            assert!(
                doc.entities_in_block(&name).any(|entity| matches!(
                    entity,
                    EntityType::Point(p) if p.location.distance(&at) < 1e-9
                )),
                "text {text:?}"
            );
        }
    }
}

/// Exploding a three-point angle that has no block yet gives its arc and
/// arrows too, not only the rays and the text (#1657).
#[test]
fn exploded_three_point_angle_has_its_arc_and_arrows() {
    let mut doc = drawing();
    let mut dim = DimensionAngular3Pt::new(point(0.0, 0.0), point(10.0, 0.0), point(0.0, 10.0));
    dim.definition_point = point(5.0, 5.0);
    let parts = doc.explode_entity(&EntityType::Dimension(Box::new(Dimension::Angular3Pt(dim))));
    let count = |name: &str| parts.iter().filter(|p| p.entity_type() == name).count();
    assert!(count("ARC") >= 1, "{:?}", parts.iter().map(|p| p.entity_type()).collect::<Vec<_>>());
    assert_eq!(count("SOLID"), 2);
    assert_eq!(count("MTEXT"), 1);
}

#[test]
fn radius() {
    let mut doc = drawing();
    let mut arc = Arc::from_center_radius_angles(point(0.0, 0.0), 50.0, 0.0, 1.5);
    arc.normal = Vector3::UNIT_Z;
    let arc = add(&mut doc, EntityType::Arc(arc));
    let on_arc = point(50.0 * 0.6, 50.0 * 0.8);
    let dim = DimensionRadius::new(point(0.0, 0.0), on_arc);
    let dimension = add_dimension(&mut doc, Dimension::Radius(dim), point(60.0, 80.0));
    let doc = round_trip(doc, dimension, &[(1, arc, DimensionOsnap::Center)]);
    assert_eq!(
        block_content(&doc, dimension),
        counts(&[("LINE", 4), ("SOLID", 1), ("MTEXT", 1), ("POINT", 2)])
    );
    assert_eq!(
        association(&doc, dimension),
        (2, vec![(1, 3, arc, 0.0, Vector3::ZERO)])
    );
}

#[test]
fn diameter() {
    let mut doc = drawing();
    let circle = Circle::from_center_radius(point(0.0, 0.0), 50.0);
    let circle = add(&mut doc, EntityType::Circle(circle));
    let dim = DimensionDiameter::new(point(30.0, 40.0), point(-30.0, -40.0));
    let dimension = add_dimension(&mut doc, Dimension::Diameter(dim), point(60.0, 80.0));
    let doc = round_trip(doc, dimension, &[(1, circle, DimensionOsnap::Center)]);
    assert_eq!(
        block_content(&doc, dimension),
        counts(&[("LINE", 4), ("SOLID", 1), ("MTEXT", 1), ("POINT", 2)])
    );
    assert_eq!(
        association(&doc, dimension),
        (2, vec![(1, 3, circle, 0.0, Vector3::ZERO)])
    );
}

#[test]
fn oblique_ticks_are_inserted_at_the_tips() {
    let mut doc = drawing();
    let mut record = acadrust::tables::BlockRecord::new("_Oblique");
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let oblique = record.handle;
    doc.block_records.add(record).unwrap();
    let style = doc.dim_styles.get_mut("Standard").unwrap();
    style.dimsah = false;
    style.dimblk = oblique;
    style.dimdle = 1.25;
    let mut dim = DimensionLinear::horizontal(point(0.0, 0.0), point(100.0, 0.0));
    dim.definition_point = point(100.0, 20.0);
    let dimension = add(&mut doc, EntityType::Dimension(Box::new(Dimension::Linear(dim))));
    let doc = round_trip(doc, dimension, &[]);
    let name = match doc.get_entity(dimension) {
        Some(EntityType::Dimension(d)) => Some(d.base().block_name.clone()),
        _ => None,
    }
    .expect("the dimension is read back");
    let ticks: Vec<_> = doc
        .entities_in_block(&name)
        .filter_map(|e| match e {
            EntityType::Insert(i) => {
                Some((i.block_name.clone(), i.insert_point, i.rotation, i.x_scale()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(ticks.len(), 2);
    assert_eq!(ticks[0].0, "_Oblique");
    assert!(ticks[0].1.distance(&point(0.0, 20.0)) < 1e-9);
    assert!(ticks[1].1.distance(&point(100.0, 20.0)) < 1e-9);
    assert!((ticks[0].2 - std::f64::consts::PI).abs() < 1e-9);
    assert!(ticks[1].2.abs() < 1e-9);
    assert!((ticks[0].3 - 2.5).abs() < 1e-9);
    // The dimension line runs DIMDLE past each tick.
    let ends: Vec<f64> = doc
        .entities_in_block(&name)
        .filter_map(|e| match e {
            EntityType::Line(l) if l.start.y == 20.0 && l.end.y == 20.0 => {
                Some([l.start.x, l.end.x])
            }
            _ => None,
        })
        .flatten()
        .collect();
    assert!(ends.iter().any(|x| (x + 1.25).abs() < 1e-9), "{ends:?}");
    assert!(ends.iter().any(|x| (x - 101.25).abs() < 1e-9), "{ends:?}");
}

/// The block's MTEXT, after building without a round trip.
fn built_text(doc: &mut CadDocument, dimension: Handle) -> acadrust::entities::MText {
    let name = doc.build_dimension_block(dimension).unwrap();
    doc.entities_in_block(&name)
        .find_map(|e| match e {
            EntityType::MText(t) => Some((**t).clone()),
            _ => None,
        })
        .expect("dimension text")
}

fn radius_dimension(doc: &mut CadDocument, positioned: Option<Vector3>) -> Handle {
    let mut dim = DimensionRadius::new(point(0.0, 0.0), point(30.0, 40.0));
    dim.base.text_middle_point = point(60.0, 80.0);
    if let Some(at) = positioned {
        dim.base.text_middle_point = at;
        dim.base.text_user_positioned = true;
    }
    add(doc, EntityType::Dimension(Box::new(Dimension::Radius(dim))))
}

/// #1496: the type's child style, a text style's fixed height, `\A1;`
/// above the line too, the arrow's base corners first, and ACAD's default place
/// for radial text along its leader.
#[test]
fn radial_text_as_acad_places_it() {
    let mut doc = drawing();
    let mut child = doc.dim_styles.get("Standard").unwrap().clone();
    child.name = "Standard$4".into();
    child.handle = doc.allocate_handle();
    child.dimtad = 1;
    child.dimtoh = false;
    child.dimgap = 0.5;
    doc.dim_styles.add(child).unwrap();
    doc.text_styles.get_mut("Standard").unwrap().height = 3.0;
    let dimension = radius_dimension(&mut doc, None);

    let text = built_text(&mut doc, dimension);
    assert_eq!(text.height, 3.0, "the fixed height wins over DIMTXT");
    assert!(text.value.starts_with("\\A1;"), "{}", text.value);
    // Two arrows and DIMGAP past the tip, half the text on, and DIMGAP and
    // half the height above the leader.
    let unit = point(0.6, 0.8);
    let up = point(-0.8, 0.6);
    let along = (text.insertion_point - point(30.0, 40.0)).dot(&unit);
    let width = along - (2.0 * 2.5 + 0.5);
    assert!(width > 0.0, "{along}");
    let off = (text.insertion_point - point(30.0, 40.0)).dot(&up);
    assert!((off - (0.5 + 1.5)).abs() < 1e-9, "{off}");
    let Some(EntityType::Dimension(dim)) = doc.get_entity(dimension) else {
        panic!()
    };
    assert_eq!(dim.base().text_middle_point, text.insertion_point);

    let name = dim.base().block_name.clone();
    let arrow = doc
        .entities_in_block(&name)
        .find_map(|e| match e {
            EntityType::Solid(s) => Some(s.as_ref().clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(arrow.third_corner, point(30.0, 40.0), "the tip is last");
    assert_eq!(arrow.fourth_corner, arrow.third_corner);
}

/// #1496: aligned radial text centred on its leader (DIMTAD 0) is drawn, the
/// leader stopping DIMGAP short of it; a measure of the font sets the width.
#[test]
fn radial_text_on_its_leader() {
    let mut doc = drawing();
    let style = doc.dim_styles.get_mut("Standard").unwrap();
    style.dimtoh = false;
    style.dimgap = 0.5;
    let dimension = radius_dimension(&mut doc, None);
    let name = doc
        .build_dimension_block_measured(dimension, &mut |_| Some((10.0, 2.5)))
        .unwrap();
    let text = doc
        .entities_in_block(&name)
        .find_map(|e| match e {
            EntityType::MText(t) => Some(t.insertion_point),
            _ => None,
        })
        .unwrap();
    // Measured 10 wide: its middle is 2 arrows, DIMGAP and 5 past the tip.
    let tip = point(30.0, 40.0);
    assert!((text - (tip + point(0.6, 0.8) * 10.5)).length() < 1e-9, "{text:?}");
    let reach = doc
        .entities_in_block(&name)
        .filter_map(|e| match e {
            // The leader, not the centre mark.
            EntityType::Line(l) if (l.start - tip).dot(&point(0.6, 0.8)) > 0.0 => {
                Some((l.end - tip).length().max((l.start - tip).length()))
            }
            _ => None,
        })
        .fold(0.0, f64::max);
    assert!((reach - 5.0).abs() < 1e-9, "the leader ends DIMGAP before the text: {reach}");
}

/// #1496: an arc's start and end are associated by their angles (the end
/// unwrapped past the start), its centre at parameter 0, and a polyline's
/// vertex as the end of the segment reaching it, by its GS marker, as ACAD
/// 2026 stores them.
#[test]
fn arcs_and_polyline_vertices_associate() {
    use acadrust::entities::LwPolyline;
    use acadrust::types::Vector2;
    let mut doc = drawing();
    let arc = Arc::from_center_radius_angles(point(0.0, 0.0), 50.0, 4.0, 1.0);
    let arc = add(&mut doc, EntityType::Arc(arc));
    let mut outline = LwPolyline::from_points(vec![
        Vector2::new(0.0, 0.0),
        Vector2::new(10.0, 0.0),
        Vector2::new(10.0, 10.0),
    ]);
    outline.is_closed = false;
    let outline = add(&mut doc, EntityType::LwPolyline(outline));
    let dimension = radius_dimension(&mut doc, Some(point(60.0, 80.0)));
    doc.associate_dimension_point(dimension, 0, arc, DimensionOsnap::Start)
        .unwrap();
    doc.associate_dimension_point(dimension, 1, arc, DimensionOsnap::End)
        .unwrap();
    doc.associate_dimension_point(dimension, 2, arc, DimensionOsnap::Center)
        .unwrap();
    doc.associate_dimension_vertex(dimension, 3, outline, 1).unwrap();
    doc.associate_dimension_vertex(dimension, 3, outline, 3)
        .unwrap_err();

    let dictionary = doc.extension_dictionary_handle(dimension).unwrap();
    let Some(ObjectType::Dictionary(d)) = doc.objects.get(&dictionary) else {
        panic!()
    };
    let Some(ObjectType::Associative(object)) = doc.objects.get(&d.get("ACAD_DIMASSOC").unwrap())
    else {
        panic!()
    };
    let AssociativeData::DimensionAssociation(value) = &object.data else {
        panic!()
    };
    let got: Vec<(u8, i32, f64)> = value
        .references
        .iter()
        .map(|r| (r[0].osnap_type, r[0].main_gs_marker, r[0].osnap_distance))
        .collect();
    let turn = 2.0 * std::f64::consts::PI;
    assert_eq!(got, vec![(13, 0, 4.0), (1, 0, 1.0 + turn), (3, 0, 0.0), (1, 1, 1.0)]);
}

/// #1496: a linear dimension's second arrow is its first mirrored (base
/// corners the other way round), the text carries its extents, and a
/// DIMPOST of `<>` takes the radius sign away where an empty one keeps it.
#[test]
fn mirrored_second_arrow_extents_and_dimpost() {
    let mut doc = drawing();
    let mut dim = DimensionLinear::horizontal(point(0.0, 0.0), point(100.0, 0.0));
    dim.definition_point = point(100.0, 20.0);
    let dimension = add_dimension(&mut doc, Dimension::Linear(dim), point(50.0, 20.0));
    let name = doc.build_dimension_block(dimension).unwrap();
    let windings: Vec<f64> = doc
        .entities_in_block(&name)
        .filter_map(|e| match e {
            EntityType::Solid(s) => {
                let (a, b, c) = (s.first_corner, s.second_corner, s.third_corner);
                Some((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x))
            }
            _ => None,
        })
        .collect();
    assert_eq!(windings.len(), 2);
    assert!(windings[0] * windings[1] < 0.0, "{windings:?}");
    let text = built_text(&mut doc, dimension);
    assert!(text.extents_width > 0.0 && text.extents_height > 0.0, "{text:?}");

    assert!(doc.dim_styles.get("Standard").unwrap().dimpost.is_empty());
    let radius = radius_dimension(&mut doc, None);
    assert!(built_text(&mut doc, radius).value.starts_with("\\A1;R"));
    doc.dim_styles.get_mut("Standard").unwrap().dimpost = "<>".into();
    let radius = radius_dimension(&mut doc, None);
    let value = built_text(&mut doc, radius).value;
    assert!(!value.contains('R'), "{value}");
}
