//! Family 1 — COGO points: the write-audit pilot formalized as a suite.
//! A point written with `add_cogo_point` (number, position, description,
//! name) survives a save and reopen bit-exact; edits (`set_cogo_point`,
//! `set_cogo_point_name`, `remove_cogo_point`) rewrite the database and the
//! `_All Points` group from the points read back (civil-write.md §3).
#![cfg(feature = "civil")]

#[path = "rt_data/mod.rs"]
mod rt_data;

use acadrust::classes::aec::civil::{add_cogo_point, add_point_group, add_point_group_query, PointQuery, cogo_points, remove_cogo_point, set_cogo_point, set_cogo_point_name, set_cogo_point_names, set_cogo_point_positions};
use acadrust::types::{Handle, Vector3};

fn point_by_number<'a>(points: &'a [acadrust::classes::aec::civil::CogoPoint], number: u32) -> &'a acadrust::classes::aec::civil::CogoPoint {
    points.iter().find(|p| p.number == number).unwrap_or_else(|| panic!("point {number} missing"))
}

/// A point group's numbers by name (its record's first text).
fn group_numbers(back: &acadrust::CadDocument, name: &str) -> Vec<u32> {
    rt_data::rt_data_objects(back, "AECC_POINT_PG")
        .into_iter()
        .find(|g| {
            let d = g.decode();
            d.strings.contains(&"AeccImpAllPointsPG".to_string()) && name == "_All Points"
                || d.strings.first().map(String::as_str) == Some(name)
        })
        .expect("point group record")
        .point_group_numbers()
}

#[test]
fn cogo_points_survive_a_roundtrip_bit_exact() {
    let mut doc = rt_data::rt_data_drawing();
    // Positions exercise all three doubles' bits, including a negative
    // elevation and values that are not representable decimals.
    let p1 = Vector3::new(100.2, 200.8, 10.125);
    let p2 = Vector3::new(150.1, 250.6, 12.5);
    let p3 = Vector3::new(-7.3, 8.9, -0.75);
    add_cogo_point(&mut doc, Some(1), p1, Some("TEST"), None, None).unwrap();
    add_cogo_point(&mut doc, Some(2), p2, None, None, None).unwrap();
    add_cogo_point(&mut doc, Some(3), p3, Some("GPS"), None, None).unwrap();
    let h2 = doc
        .entities()
        .find_map(|e| match e {
            acadrust::entities::EntityType::Extended(x) => match &x.data {
                acadrust::entities::ExtendedEntityData::Civil(d) if d.cogo_point_number() == Some(2) => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        })
        .unwrap();
    set_cogo_point_name(&mut doc, h2, Some("Alpha")).unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let points = cogo_points(&back);
    assert_eq!(points.len(), 3);

    let got1 = point_by_number(&points, 1);
    assert_eq!(got1.position, p1, "position bit-exact");
    assert_eq!(got1.description.as_deref(), Some("TEST"));
    assert_eq!(got1.name, None);
    assert_ne!(got1.style, 0, "a point without a style gets the default point style");
    assert_ne!(got1.label_style, 0, "and the default label style");

    let got2 = point_by_number(&points, 2);
    assert_eq!(got2.position, p2);
    assert_eq!(got2.description, None);
    assert_eq!(got2.name.as_deref(), Some("Alpha"));

    let got3 = point_by_number(&points, 3);
    assert_eq!(got3.position, p3);
    assert_eq!(got3.description.as_deref(), Some("GPS"));
    assert_eq!(got3.name, None);

    // The `_All Points` group holds every point in stored order.
    assert_eq!(group_numbers(&back, "_All Points"), vec![1, 2, 3]);
}

#[test]
fn cogo_point_edits_rewrite_the_database_and_the_groups() {
    let mut doc = rt_data::rt_data_drawing();
    add_cogo_point(&mut doc, Some(1), Vector3::new(0.0, 0.0, 0.0), None, None, None).unwrap();
    let h2 = add_cogo_point(&mut doc, Some(2), Vector3::new(10.0, 0.0, 5.0), Some("OLD"), None, None).unwrap();
    let h3 = add_cogo_point(&mut doc, Some(3), Vector3::new(20.0, 0.0, 7.0), None, None, None).unwrap();
    add_point_group(&mut doc, "G", Some("grp"), &[1, 3]).unwrap();

    set_cogo_point(&mut doc, h2, 5, Vector3::new(12.5, -3.25, 6.75), Some("NEW")).unwrap();
    set_cogo_point_name(&mut doc, h2, Some("renamed")).unwrap();
    remove_cogo_point(&mut doc, h3).unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let points = cogo_points(&back);
    assert_eq!(points.iter().map(|p| p.number).collect::<Vec<_>>(), vec![1, 5], "point 3 removed, 2 renumbered 5");
    let five = point_by_number(&points, 5);
    assert_eq!(five.position, Vector3::new(12.5, -3.25, 6.75));
    assert_eq!(five.description.as_deref(), Some("NEW"));
    assert_eq!(five.name.as_deref(), Some("renamed"));
    // A named group rewrites with the members its query selects among the
    // points that are left: its number list (1, 3) now selects only 1.
    assert_eq!(group_numbers(&back, "G"), vec![1]);
    assert_eq!(group_numbers(&back, "_All Points"), vec![1, 5]);
}

#[test]
fn many_points_are_named_at_once_or_not_at_all() {
    let mut doc = rt_data::rt_data_drawing();
    let new: Vec<_> = (0..4).map(|k| (None, Vector3::new(f64::from(k), 0.0, 0.0), None)).collect();
    let h = acadrust::classes::aec::civil::create::add_cogo_points(&mut doc, &new, None).unwrap();
    let names = |doc: &acadrust::CadDocument| cogo_points(doc).into_iter().map(|p| p.name).collect::<Vec<_>>();
    let some = |n: &str| Some(n.to_string());

    set_cogo_point_names(&mut doc, &[(h[0], Some("CG01")), (h[1], Some("CG02")), (h[2], Some("CG03"))]).unwrap();
    let back = rt_data::rt_data_roundtrip(&doc);
    assert_eq!(names(&back), vec![some("CG01"), some("CG02"), some("CG03"), None]);

    set_cogo_point_names(&mut doc, &[(h[0], Some("CG02")), (h[1], Some("CG01")), (h[2], None)]).unwrap();
    let swapped = vec![some("CG02"), some("CG01"), None, None];
    assert_eq!(names(&doc), swapped);

    let refusals: [Vec<(Handle, Option<&str>)>; 5] = [
        vec![(h[2], Some("A")), (h[3], Some("cg01"))],
        vec![(h[2], Some("A")), (h[3], Some("a"))],
        vec![(h[2], Some("A")), (h[3], Some(" "))],
        vec![(h[2], Some("A")), (h[2], Some("B"))],
        vec![(h[2], Some("A")), (Handle::new(0xFFFF_FFF0), Some("B"))],
    ];
    for refused in refusals {
        assert!(set_cogo_point_names(&mut doc, &refused).is_err(), "{refused:?}");
        assert_eq!(names(&doc), swapped, "nothing named by a refusal");
    }
    set_cogo_point_names(&mut doc, &[]).unwrap();
}

/// The database's point of the drawing point `handle`.
fn point_of(doc: &acadrust::CadDocument, handle: Handle) -> acadrust::classes::aec::civil::CogoPoint {
    let number = match doc.get_entity(handle) {
        Some(acadrust::entities::EntityType::Extended(x)) => match &x.data {
            acadrust::entities::ExtendedEntityData::Civil(d) => d.cogo_point_number(),
            _ => None,
        },
        _ => None,
    };
    point_by_number(&cogo_points(doc), number.expect("a COGO point")).clone()
}

/// The drawing as the bytes of a saved DWG, the same drawing giving the
/// same bytes.
fn saved(doc: &acadrust::CadDocument) -> Vec<u8> {
    acadrust::DwgWriter::write_to_vec(doc).expect("write the DWG")
}

#[test]
fn many_points_are_moved_at_once_as_one_by_one() {
    let mut doc = rt_data::rt_data_drawing();
    let originals: Vec<_> = (0..4).map(|k| (None, Vector3::new(500_000.0 + f64::from(k), 6_900_000.0, f64::from(k)), Some("KB"))).collect();
    let mut h = acadrust::classes::aec::civil::create::add_cogo_points(&mut doc, &originals, None).unwrap();
    // Copies of the first two, in the same places.
    h.extend(acadrust::classes::aec::civil::create::add_cogo_points(&mut doc, &originals[..2], None).unwrap());
    set_cogo_point_name(&mut doc, h[1], Some("CG01")).unwrap();
    // A group that the new levels change the members of.
    add_point_group_query(&mut doc, "High", None, &PointQuery::ElevationRange(10.0, 20.0)).unwrap();

    let moved = [(h[1], Vector3::new(500_001.5, 6_900_000.25, 11.5)), (h[2], Vector3::new(500_002.0, 6_900_000.0, 12.0)), (h[4], Vector3::new(500_000.0, 6_900_000.0, 13.0))];
    let mut one_by_one = doc.clone();
    for &(point, at) in &moved {
        let p = point_of(&one_by_one, point);
        set_cogo_point(&mut one_by_one, point, p.number, at, p.description.as_deref()).unwrap();
    }
    let mut at_once = doc.clone();
    set_cogo_point_positions(&mut at_once, &moved).unwrap();

    assert_eq!(cogo_points(&at_once), cogo_points(&one_by_one));
    assert_eq!(group_numbers(&at_once, "High"), vec![2, 3, 5]);
    assert!(saved(&at_once) == saved(&one_by_one), "the saved drawings differ");
    let back = rt_data::rt_data_roundtrip(&at_once);
    assert_eq!(point_of(&back, h[1]).name.as_deref(), Some("CG01"));
    assert_eq!(point_of(&back, h[0]).position, originals[0].1, "a point not named is left alone");
}

#[test]
fn a_refused_move_leaves_the_drawing_as_it_was() {
    let mut doc = rt_data::rt_data_drawing();
    let h = add_cogo_point(&mut doc, Some(1), Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
    let before = saved(&doc);
    let to = Vector3::new(4.0, 5.0, 6.0);
    let refusals = [
        vec![(h, to), (Handle::new(0xFFFF_FFF0), to)],
        vec![(h, to), (h, to)],
        vec![(h, Vector3::new(f64::NAN, 0.0, 0.0))],
    ];
    for refused in refusals {
        assert!(set_cogo_point_positions(&mut doc, &refused).is_err(), "{refused:?}");
        assert!(saved(&doc) == before, "{refused:?}");
    }
    set_cogo_point_positions(&mut doc, &[]).unwrap();
    assert!(saved(&doc) == before);
}
