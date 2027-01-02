//! Moving the records of Plant entities.

use super::super::motion::{all_objects, has_unknown_point, transform_with, Motion};
use super::super::record::{AecRecord, AecValue};
use crate::types::{Transform, Vector3};

/// Moves, turns or uniformly scales the record of an entity. Returns false and
/// leaves the record alone when it cannot do all of that: for a mirror or an
/// uneven scale, for a class that is not an entity, for a scale of pipes and
/// steel, whose sizes come from a catalogue, and for the few connectors and
/// diagram lines with a point whose meaning is not known.
///
/// The cached picture of the entity is not part of its record: the caller
/// moves that too. So are the ports in the records that say which parts are
/// joined ([`super::Dependencies`]).
pub fn transform_record(record: &mut AecRecord, transform: &Transform) -> bool {
    transform_with(record, transform, |motion, record| match record.class_name.as_str() {
        "AcPpAsset" | "AcPpDynamicAsset" | "AcPpDynamicOffPage" => {
            motion.points(record, &["position"]);
            motion.directions(record, &["x_axis", "normal"]);
            motion.lengths(record, &["scale_x", "scale_y", "scale_z"]);
            !has_unknown_point(record)
        }
        "AcPpLineSegment" => line(motion, record),
        _ if motion.scales() => false,
        "AcPpDb3dConnector" if record.integer("has_point") != Some(0) => false,
        "AcPpDb3dPipe"
        | "AcPpDb3dPipeInlineAsset"
        | "AcPpDb3dSupport"
        | "AcPpDb3dIsoSphereSymbol"
        | "AcPpDb3dConnector"
        | "AcPpDb3dEquipment"
        | "AcPpDb3dStructureAnchorage"
        | "AcPpDb3dStructureGrid" => frame(motion, record),
        "AcPpDb3dStructureMember"
        | "AcPpDb3dStructurePlate"
        | "AcPpDb3dStructureGrating"
        | "AcPpDb3dStructureRailing" => frame(motion, record) && steel(motion, record),
        // The shapes of a ladder are in its frame.
        "AcPpDb3dStructureLadder" => all_objects(record, "frame", |record| frame(motion, record)),
        _ => false,
    })
}

fn line(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    motion.points(record, &["vertex"]);
    all_objects(record, "crossing", |gap| {
        motion.points(gap, &["from", "to"]);
        true
    }) && all_objects(record, "inline_item", |item| {
        motion.points(item, &["from", "to", "position"]);
        motion.only_moves() || item.point("offset") == Some(Vector3::ZERO)
    })
}

fn frame(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    motion.points(record, &["origin", "start", "end", "joined_position"]);
    motion.directions(record, &["x_axis", "y_axis", "z_axis", "joined_direction"]);
    !has_unknown_point(record)
}

/// The frames a steel part owns, and those of its shapes.
fn steel(motion: &Motion<'_>, record: &mut AecRecord) -> bool {
    record.fields.iter_mut().all(|field| match &mut field.value {
        AecValue::Object(object) => match object.class_name.as_str() {
            "AcPpFrame" => frame(motion, object),
            "AcPpShape" => !has_unknown_point(object) && steel(motion, object),
            _ => true,
        },
        _ => true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::plant::{Beam, Plate, SchematicAsset};
    use crate::classes::record::{blank_record, written_record, AecField};
    use crate::types::{DxfVersion, Vector2};
    use std::f64::consts::FRAC_PI_2;

    fn near(one: Vector3, two: Vector3) -> bool {
        (one - two).length() < 1e-9
    }

    /// A member of zeros with unit axes, whose profile has the given sizes.
    fn steel_record(class: &str, kind: i32, sizes: &[f64]) -> AecRecord {
        fn units(record: &mut AecRecord) {
            for (name, axis) in [("x_axis", Vector3::UNIT_X), ("y_axis", Vector3::UNIT_Y), ("z_axis", Vector3::UNIT_Z)] {
                record.set(name, AecValue::Point(axis));
            }
            for field in &mut record.fields {
                if let AecValue::Object(object) = &mut field.value {
                    units(object);
                }
            }
        }
        let mut record = blank_record(class);
        units(&mut record);
        let mut shape = record.object("shape").unwrap().clone();
        shape.set("kind", AecValue::Long(kind));
        let mut profile = shape.object("profile").unwrap().clone();
        profile.fields[0].value = AecValue::Long(sizes.len() as i32);
        let sizes = sizes.iter().map(|size| AecField { name: "size".into(), value: AecValue::Real(*size) });
        profile.fields.splice(1..1, sizes);
        shape.set("profile", AecValue::Object(Box::new(profile)));
        record.set("shape", AecValue::Object(Box::new(shape)));
        record
    }

    #[test]
    fn a_beam_turns_with_its_frames() {
        let mut record = steel_record("AcPpDb3dStructureMember", 1, &[200.0, 100.0]);
        record.set("end", AecValue::Point(Vector3::new(0.0, 0.0, 3000.0)));
        // Memory that was never set may hold anything.
        let mut shape = record.object("shape").unwrap().clone();
        let mut profile = shape.object("profile").unwrap().clone();
        let unset = [f64::from_bits(0x7ff4_dead_beef_0001), -0.0, f64::INFINITY];
        for (field, value) in profile.fields.iter_mut().filter(|field| field.name.is_empty()).filter(|field| matches!(field.value, AecValue::Real(_))).zip(unset) {
            field.value = AecValue::Real(value);
        }
        shape.set("profile", AecValue::Object(Box::new(profile)));
        record.set("shape", AecValue::Object(Box::new(shape)));
        for version in [DxfVersion::AC1018, DxfVersion::AC1027, DxfVersion::AC1032] {
            assert!(written_record(&record, version).unwrap().same_bits(&record));
        }

        let turn = Transform::from_rotation(Vector3::UNIT_X, -FRAC_PI_2)
            .then(&Transform::from_translation(Vector3::new(10.0, 0.0, 0.0)));
        assert!(transform_record(&mut record, &turn));
        let beam = Beam::of(&record).unwrap();
        assert!(near(beam.start, Vector3::new(10.0, 0.0, 0.0)));
        assert!(near(beam.end, Vector3::new(10.0, 3000.0, 0.0)));
        assert!(near(beam.shape.frame.z_axis, Vector3::UNIT_Y));
        assert!(near(beam.end_frame.origin, beam.start));
        assert_eq!(beam.shape.sizes, [200.0, 100.0]);
        assert!(!transform_record(&mut record, &Transform::from_scale(2.0)));
        assert_eq!(Beam::of(&record).unwrap(), beam);
    }

    #[test]
    fn a_plate_has_the_corners_of_its_outline() {
        let sizes = [0.0, 0.0, 0.0, 1.0, 40.0, 0.0, 1.0, 40.0, 30.0, 1.0, 0.0, 0.0];
        let plate = Plate::of(&steel_record("AcPpDb3dStructurePlate", -1, &sizes)).unwrap();
        let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 0.0)].map(|(x, y)| Vector2::new(x, y));
        assert_eq!(plate.outline.unwrap(), corners);
        let curved = [0.0, 0.0, 0.0, 2.0, 40.0, 0.0];
        assert_eq!(Plate::of(&steel_record("AcPpDb3dStructurePlate", -1, &curved)).unwrap().outline, None);
    }

    #[test]
    fn a_schematic_asset_scales() {
        let mut record = blank_record("AcPpDynamicOffPage");
        record.set("position", AecValue::Point(Vector3::new(1.0, 2.0, 0.0)));
        record.set("x_axis", AecValue::Point(Vector3::UNIT_X));
        record.set("scale_x", AecValue::Real(-1.5));
        assert!(transform_record(&mut record, &Transform::from_scale(2.0)));
        let asset = SchematicAsset::of(&record).unwrap();
        assert_eq!((asset.position, asset.x_axis), (Vector3::new(2.0, 4.0, 0.0), Vector3::UNIT_X));
        assert_eq!(asset.scale.x, -3.0);
    }
}
