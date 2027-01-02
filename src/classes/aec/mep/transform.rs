//! Moving the records of MEP entities.

use super::super::record::{AecRecord, AecValue};
use crate::classes::motion::{all_objects, transform_with, Motion};
use crate::types::{Transform, Vector3};

/// Moves or turns the record of a run, fitting, wire or other part. All of its
/// geometry is in its own axes, so those are what changes; the lines it
/// keeps of its picture, which are in world coordinates, are taken out, as
/// they are in an object that has not been drawn yet.
///
/// Returns false and leaves the record alone for what it cannot do: a mirror
/// or a scale, as sizes come from a catalogue; a wire with offsets at its marks
/// that is turned; a label, which follows its curve; and other classes.
///
/// The cached picture of the entity is not part of its record: the caller
/// moves that too.
pub fn transform_record(record: &mut AecRecord, transform: &Transform) -> bool {
    let placed = matches!(
        record.class_name.as_str(),
        "AecbDbDuct"
            | "AecbDbPipe"
            | "AecbDbConduit"
            | "AecbDbCableTray"
            | "AecbDbDuctFlex"
            | "AecbDbPipeFlex"
            | "AecbDbDuctFitting"
            | "AecbDbPipeFitting"
            | "AecbDbConduitFitting"
            | "AecbDbCableTrayFitting"
            | "AecbDbWire"
            | "AecbDbSchematicPipe"
            | "AecbDbSchematicPipeFitting"
            | "AecbDbDevice"
            | "AecbDbPanel"
            | "AecbDbMvPart"
    );
    placed
        && transform_with(record, transform, |motion, record| {
            !motion.scales() && record.body_mut().is_some_and(|body| place(motion, body))
        })
}

fn place(motion: &Motion<'_>, body: &mut AecRecord) -> bool {
    motion.points(body, &["origin"]);
    motion.directions(body, &["x_axis", "y_axis", "z_axis"]);
    let unmarked = |marks: &mut AecRecord| {
        all_objects(marks, "item", |mark| {
            mark.fields.iter().all(|field| !matches!(field.value, AecValue::Point(offset) if offset != Vector3::ZERO))
        })
    };
    drop_graphics(body) && (motion.only_moves() || all_objects(body, "marks", unmarked))
}

/// Takes the picture and the crossings out of the record.
fn drop_graphics(body: &mut AecRecord) -> bool {
    let Some(at) = body.fields.iter().position(|field| field.name == "cached") else {
        return false;
    };
    if body.fields[at].value == AecValue::Bit(false) {
        return true;
    }
    body.fields[at].value = AecValue::Bit(false);
    // Three lists follow: pictures of two bytes and an object, and two of crossings.
    for fields in [3, 1, 1] {
        let Some(AecValue::Long(count)) = body.fields.get(at + 1).map(|field| &field.value) else {
            return false;
        };
        let end = at + 2 + fields * usize::try_from(*count).unwrap_or(0);
        if end > body.fields.len() {
            return false;
        }
        body.fields.drain(at + 1..end);
    }
    true
}

#[cfg(all(test, feature = "arch"))]
mod tests {
    use super::super::{connectors, Guide, Run, Section, Wire};
    use super::*;
    use crate::classes::record::{from_text, written_record};
    use crate::types::{DxfVersion, Vector2};
    use std::f64::consts::FRAC_PI_2;

    const FRAME: &str = r#"0 1 - 1,2,3 1,0,0 0,1,0 0,0,1 "" @0/3"#;
    const CONNECTOR: &str = "(AecbConnector 0 1,0,0 2 2 1 0 0 0 0 1 0 \"\" @5 @6 1 @120 1 4)";

    fn segment(profile: &str, guide: &str) -> String {
        format!(r#"(AecbImpSegment {FRAME} "" 0 @0 {profile} - 0 0 0 0 1 0,0 0,0 5 5 [{guide}])"#)
    }

    fn duct(ring: &str) -> AecRecord {
        let segment = segment(&format!("(AecGeProfile [{ring}] 1)"), "(AecbGeGuideLineSeg3d 0,0,0 1,0,0 0,0,1 50)");
        let drawn = "1 1 2 3 (AecbGraphics) 2 @77/4 @78/4 0";
        let text = format!("(AecbImpDuct {FRAME} [{CONNECTOR}] @9 - 0 1 0 {drawn} - 0 {segment} 0 @0 @0 0 0 1.5)");
        from_text("AecbDbDuct", &text, 1.0).unwrap()
    }

    #[test]
    fn a_duct_turns_and_drops_its_picture() {
        let mut record = duct(r#"(AecGeRing 70 "" 70 1 (AecGeSegment2d 8) 1 1 0 0 0 2.5)"#);
        assert_eq!(written_record(&record, DxfVersion::AC1032).unwrap(), record);
        let run = Run::of(&record).unwrap();
        assert_eq!(run.section, Some(Section::Circle { radius: 2.5 }));
        assert_eq!((run.start(), run.end()), (Vector3::new(1.0, 2.0, 3.0), Vector3::new(51.0, 2.0, 3.0)));
        assert_eq!(run.insulation_thickness, 1.5);
        let ends = connectors(&record);
        assert_eq!((ends[0].id, &ends[0].connected[..]), (2, &[(crate::types::Handle::new(120), 4)][..]));

        assert!(transform_record(&mut record, &Transform::from_rotation(Vector3::UNIT_Z, FRAC_PI_2)));
        let turned = Run::of(&record).unwrap();
        assert!((turned.end() - Vector3::new(-2.0, 51.0, 3.0)).length() < 1e-9);
        let body = record.body().unwrap();
        assert_eq!(body.integer("cached"), Some(0));
        assert_eq!(body.all("graphics").chain(body.all("crossing")).count(), 0);
        assert_eq!(written_record(&record, DxfVersion::AC1032).unwrap(), record);
        assert!(!transform_record(&mut record, &Transform::from_scale(2.0)));
    }

    #[test]
    fn a_rectangular_section_is_around_the_axis() {
        let side = "(AecGeSegment2d 8)";
        let ring = format!(r#"(AecGeRing 70 "" 70 4 {side} {side} {side} {side} 1 1 1 0 0 1 10 0 1 10 4 1 0 4)"#);
        let corners = [(-5.0, -2.0), (5.0, -2.0), (5.0, 2.0), (-5.0, 2.0)].map(|(x, y)| (Vector2::new(x, y), 0.0));
        assert_eq!(Run::of(&duct(&ring)).unwrap().section, Some(Section::Ring(corners.to_vec())));
    }

    #[test]
    fn a_wire_with_offsets_at_its_marks_only_moves() {
        let wire = |offset: &str| {
            let segment = segment("-", "(AecbGeGuideCircleArc3d 0,0,0 0,1,0 0,0,1 20 0.5)");
            let ends = "1 @11 @12 1 1 0 0 0 8";
            let text = format!(
                "(AecbImpWire {FRAME} [] @9 - 0 1 0 0 - 0 [{segment}] {ends} [(AecbWireMark 0.5 0 0 0 {offset})])"
            );
            from_text("AecbDbWire", &text, 1.0).unwrap()
        };
        let turn = Transform::from_rotation(Vector3::UNIT_Z, 1.0);
        let mut marked = wire("0.1,0.2,0");
        assert!(matches!(Wire::of(&marked).unwrap().guides[..], [Guide::Arc { sweep: 0.5, .. }]));
        assert!(!transform_record(&mut marked, &turn));
        assert!(transform_record(&mut marked, &Transform::from_translation(Vector3::UNIT_X)));
        assert!(transform_record(&mut wire("0,0,0"), &turn));
    }
}
