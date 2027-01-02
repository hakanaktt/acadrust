//! Moving the records of Mechanical entities.

use super::super::motion::{all_objects, has_unknown_point, transform_with, Motion};
use super::super::record::{AecRecord, AecValue};
use crate::types::Transform;

/// Moves, turns or uniformly scales the record of an entity: its position and
/// axes, leaders, points and curves, and the place on other geometry it is
/// attached to. Returns false and leaves the record alone when it cannot do
/// all of that: for a mirror or an uneven scale, for a class that is not an
/// entity with a known form, and for a scale where the record holds sizes
/// whose unit is not known (notes, section and detail symbols, hole charts, an
/// attached annotation, a balloon with a leader gap, parts with other curves
/// than lines, circles and arcs).
///
/// The cached picture of the entity is not part of its record: the caller
/// moves that too.
pub fn transform_record(record: &mut AecRecord, transform: &Transform) -> bool {
    transform_with(record, transform, |motion, record| match record.class_name.as_str() {
        "AmgStdPart" => part(motion, record),
        "AcmBalloon" | "AcmDatumId" | "AcmFCF" | "AcmId" | "AcmPartList" | "AcmPartRef" | "AcmWelding" => {
            symbol(motion, record)
        }
        "AmdtNote" | "AmdtSectionSym" | "AmdtSectionSymLabel" | "AmdtDetailSym" | "AmdtDetailSymLabel"
        | "AcAmgHoleChartPoint" | "AcAmgHoleChartOrigin" | "AcAmgHoleChartCompleteTable"
        | "AcAmgHoleChartOverviewTable" => !motion.scales() && symbol(motion, record),
        _ => false,
    })
}

fn symbol(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    motion.points(record, &["insertion", "position", "point", "center"]);
    motion.directions(record, &["x_axis", "y_axis", "normal"]);
    motion.vectors(record, &["offset", "name_offset"]);
    motion.lengths(record, &["scale"]);
    let moved_lines = |lines: &mut AecRecord| {
        all_objects(lines, "line", |line| {
            motion.points(line, &["point"]);
            !motion.scales()
        })
    };
    !has_unknown_point(record)
        && all_objects(record, "leader", |record| leader(motion, record))
        && all_objects(record, "second_leader", |record| leader(motion, record))
        && all_objects(record, "attached", |record| attachment(motion, record))
        && all_objects(record, "id", |record| text(motion, record))
        && all_objects(record, "text", |record| text(motion, record))
        && all_objects(record, "extension_lines", moved_lines)
        && all_objects(record, "list", |list| !has_unknown_point(list))
}

fn text(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    motion.points(record, &["position", "line_start", "line_end"]);
    !has_unknown_point(record)
        && all_objects(record, "text", |text| {
            motion.points(text, &["insertion"]);
            motion.directions(text, &["normal", "x_axis"]);
            !has_unknown_point(text)
        })
}

fn leader(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    motion.vectors(record, &["landing"]);
    motion.directions(record, &["direction", "direction_2"]);
    !has_unknown_point(record)
        && (!motion.scales() || record.real("start_gap") == Some(0.0))
        && all_objects(record, "root", |record| node(motion, record))
}

fn node(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    motion.points(record, &["point"]);
    all_objects(record, "attached", |record| attachment(motion, record))
        && all_objects(record, "node", |record| node(motion, record))
}

/// The place an annotation touches. What it says of the other geometry itself
/// stays, as that does not move with the annotation.
fn attachment(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    motion.points(record, &["point"]);
    motion.directions(record, &["normal", "direction"]);
    !motion.scales() && !has_unknown_point(record)
}

fn part(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    if motion.scales() {
        // The layers of a line change at lengths, those of a curve at angles.
        let straight = |value: &AecValue| {
            let curve = value.as_object().and_then(AecRecord::body);
            curve.is_some_and(|curve| matches!(curve.class_name.as_str(), "GeDbLine" | "GeDbCenterline"))
        };
        let mut lines = record.all("curve").map(straight).collect::<Vec<_>>().into_iter();
        all_objects(record, "sub_entity", |pieces| {
            if lines.next() == Some(true) {
                motion.lengths(pieces, &["end_parameter"]);
            }
            true
        });
        if record.real("part_scale").is_none() {
            return false;
        }
    }
    motion.points(record, &["placement", "placement_2"]);
    motion.lengths(record, &["part_scale"]);
    let moved_system = |system: &mut AecRecord| {
        motion.points(system, &["origin"]);
        motion.directions(system, &["x_axis", "y_axis"]);
        true
    };
    !has_unknown_point(record)
        && all_objects(record, "system", moved_system)
        && record.fields.iter_mut().all(|field| match &mut field.value {
            AecValue::Object(object) => match object.class_name.as_str() {
                "GeAny" | "GeDbRegion" => curve(motion, object),
                _ => true,
            },
            _ => true,
        })
}

fn curve(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    let known = match record.class_name.as_str() {
        "GeDbPoint" => {
            motion.points(record, &["point"]);
            true
        }
        "GeDbLine" | "GeDbCenterline" => {
            motion.points(record, &["start", "end"]);
            motion.lengths(record, &["overshoot"]);
            true
        }
        // The directions of a curve have the scale of the part as length.
        "GeDbCircle" | "GeDbArc" => {
            motion.points(record, &["center"]);
            motion.vectors(record, &["normal", "reference", "start_vector", "end_vector"]);
            motion.lengths(record, &["radius"]);
            true
        }
        "GeDbXLine" | "GeDbEllipse" | "GeDbEllArc" | "GeDbPolyline" => {
            motion.points(record, &["point", "center"]);
            motion.directions(record, &["direction", "normal", "major_axis", "start_vector", "end_vector"]);
            !motion.scales()
        }
        // A plane with its equation stored would have to move with it.
        "GePlane" => !record.fields.iter().any(|field| matches!(field.value, AecValue::Pair(_))),
        "GeAny" | "GeDbLoop" | "GeDbRegion" | "GeRegionLoop" => true,
        // Free values of the part.
        "GeVariant" => return true,
        _ => false,
    };
    known
        && !has_unknown_point(record)
        && record.fields.iter_mut().all(|field| match &mut field.value {
            AecValue::Object(object) => curve(motion, object),
            _ => true,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::mechanical::{Balloon, CurveShape, StandardPart};
    use crate::classes::record::{blank_record, written_record, AecField};
    use crate::types::{DxfVersion, Vector3};
    use std::f64::consts::FRAC_PI_2;

    fn object(record: AecRecord) -> AecValue {
        AecValue::Object(Box::new(record))
    }

    /// Adds an object to the array that ends at the field `at`.
    fn insert(record: &mut AecRecord, at: usize, name: &str, value: AecRecord) {
        record.fields[at].value = match record.fields[at].value {
            AecValue::Short(count) => AecValue::Short(count + 1),
            AecValue::Long(count) => AecValue::Long(count + 1),
            ref other => panic!("{other:?} is not a count"),
        };
        record.fields.insert(at + 1, AecField { name: name.into(), value: object(value) });
    }

    fn index(record: &AecRecord, name: &str) -> usize {
        record.fields.iter().position(|field| field.name == name).unwrap()
    }

    fn near(one: Vector3, two: Vector3) -> bool {
        (one - two).length() < 1e-9
    }

    fn balloon(gap: f64) -> AecRecord {
        let point = |x, y| AecValue::Point(Vector3::new(x, y, 0.0));
        let mut tip = blank_record("AcmLeaderNode");
        tip.set("point", point(30.0, 5.0));
        let mut root = blank_record("AcmLeaderNode");
        root.set("point", point(10.0, 5.0));
        // The children follow the whole node, their count does not.
        let count = root.fields.iter().position(|field| matches!(field.value, AecValue::Long(_))).unwrap();
        root.fields[count].value = AecValue::Long(2);
        for _ in 0..2 {
            root.fields.push(AecField { name: "node".into(), value: object(tip.clone()) });
        }
        let mut leader = blank_record("AcmLeader");
        leader.set("root", object(root));
        leader.set("start_gap", AecValue::Real(gap));
        let mut record = blank_record("AcmBalloon");
        record.set("x_axis", point(1.0, 0.0));
        record.set("y_axis", point(0.0, 1.0));
        record.set("normal", AecValue::Point(Vector3::UNIT_Z));
        record.set("scale", AecValue::Real(1.5));
        record.set("position", point(10.0, 5.0));
        let count = index(&record, "symbol_standard") + 1;
        insert(&mut record, count, "leader", leader);
        record
    }

    #[test]
    fn a_balloon_moves_with_its_leader() {
        let mut record = balloon(4.0);
        assert_eq!(written_record(&record, DxfVersion::AC1032).unwrap(), record);
        let turn = Transform::from_rotation(Vector3::UNIT_Z, FRAC_PI_2)
            .then(&Transform::from_translation(Vector3::new(100.0, 0.0, 0.0)));
        assert!(transform_record(&mut record, &turn));
        let moved = Balloon::of(&record).unwrap();
        assert!(near(moved.position, Vector3::new(95.0, 10.0, 0.0)));
        assert!(near(record.point("x_axis").unwrap(), Vector3::UNIT_Y));
        let arrows: Vec<_> = moved.leaders[0].arrows().collect();
        assert_eq!(arrows.len(), 2);
        assert!(arrows.iter().all(|arrow| near(*arrow, Vector3::new(95.0, 30.0, 0.0))));

        let before = record.clone();
        assert!(!transform_record(&mut record, &Transform::from_mirror_x()));
        assert!(!transform_record(&mut record, &Transform::from_scale(2.0)), "the unit of a gap is not known");
        assert_eq!(record, before);

        let mut record = balloon(0.0);
        assert!(transform_record(&mut record, &Transform::from_scale(2.0)));
        assert_eq!(record.real("scale"), Some(3.0));
        assert_eq!(record.point("x_axis"), Some(Vector3::UNIT_X));
    }

    #[test]
    fn the_curves_of_a_standard_part_scale_with_it() {
        let mut line = blank_record("GeDbLine");
        line.set("end", AecValue::Point(Vector3::new(7.0, 0.0, 0.0)));
        let mut circle = blank_record("GeDbCircle");
        circle.set("normal", AecValue::Point(Vector3::UNIT_Z));
        circle.set("radius", AecValue::Real(2.5));
        let mut record = blank_record("AmgStdPart");
        record.fields.push(AecField { name: "part_scale".into(), value: AecValue::Real(1.0) });
        for curve in [line, circle] {
            let mut any = blank_record("AmgSubEntity");
            any.class_name = "GeAny".into();
            any.fields = vec![AecField { name: String::new(), value: object(curve) }];
            record.fields.push(AecField { name: "curve".into(), value: object(any) });
            let mut pieces = blank_record("AmgSubEntity");
            pieces.fields.push(AecField { name: "end_parameter".into(), value: AecValue::Real(6.0) });
            pieces.fields.push(AecField { name: "layer_key".into(), value: AecValue::Text("KEY".into()) });
            record.fields.push(AecField { name: "sub_entity".into(), value: object(pieces) });
        }
        assert!(transform_record(&mut record, &Transform::from_scale(2.0)));
        let part = StandardPart::of(&record).unwrap();
        assert_eq!(part.scale, Some(2.0));
        assert_eq!(part.curves[0].shape, CurveShape::Line { start: Vector3::ZERO, end: Vector3::new(14.0, 0.0, 0.0) });
        assert_eq!(part.curves[0].pieces, [(12.0, "KEY".to_string())]);
        let circle = CurveShape::Circle { center: Vector3::ZERO, normal: Vector3::new(0.0, 0.0, 2.0), radius: 5.0 };
        assert_eq!(part.curves[1].shape, circle);
        assert_eq!(part.curves[1].pieces, [(6.0, "KEY".to_string())]);
    }
}
