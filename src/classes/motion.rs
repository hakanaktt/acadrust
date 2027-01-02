//! Moving, turning and uniformly scaling the named fields of a record.

#![cfg_attr(
    not(all(feature = "mechanical", feature = "plant")),
    allow(dead_code, reason = "each toolset needs some of these")
)]

use super::record::{AecRecord, AecValue};
use crate::types::{Transform, Vector3};

/// A transform that keeps the shape of what it moves.
pub(super) struct Motion<'a> {
    transform: &'a Transform,
    pub scale: f64,
}

impl<'a> Motion<'a> {
    /// `None` for a mirror, a shear, an uneven scale or a scale of zero.
    fn of(transform: &'a Transform) -> Option<Self> {
        let [x, y, z] = [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z].map(|axis| transform.apply_rotation(axis));
        let scale = x.length();
        let near = |value: f64| value.abs() <= 1e-9 * scale * scale;
        let even = near(y.dot(&y) - scale * scale) && near(z.dot(&z) - scale * scale);
        let square = near(x.dot(&y)) && near(y.dot(&z)) && near(z.dot(&x));
        let kept = scale.is_finite() && scale > 1e-12 && even && square && x.cross(&y).dot(&z) > 0.0;
        kept.then_some(Self { transform, scale: if (scale - 1.0).abs() < 1e-12 { 1.0 } else { scale } })
    }

    pub fn scales(&self) -> bool {
        self.scale != 1.0
    }

    /// Whether nothing turns or changes its size.
    pub fn only_moves(&self) -> bool {
        [Vector3::UNIT_X, Vector3::UNIT_Y].iter().all(|axis| self.transform.apply_rotation(*axis) == *axis)
    }

    pub fn points(&self, record: &mut AecRecord, names: &[&str]) {
        each_point(record, names, |point| self.transform.apply(point));
    }

    /// Differences of two points.
    pub fn vectors(&self, record: &mut AecRecord, names: &[&str]) {
        each_point(record, names, |vector| self.transform.apply_rotation(vector));
    }

    /// Axes: they turn and keep their length.
    pub fn directions(&self, record: &mut AecRecord, names: &[&str]) {
        each_point(record, names, |axis| self.transform.apply_rotation(axis) / self.scale);
    }

    pub fn lengths(&self, record: &mut AecRecord, names: &[&str]) {
        for field in record.fields.iter_mut().filter(|field| names.contains(&field.name.as_str())) {
            if let AecValue::Real(value) = &mut field.value {
                *value *= self.scale;
            }
        }
    }
}

fn each_point(record: &mut AecRecord, names: &[&str], change: impl Fn(Vector3) -> Vector3) {
    for field in record.fields.iter_mut().filter(|field| names.contains(&field.name.as_str())) {
        if let AecValue::Point(point) = &mut field.value {
            *point = change(*point);
        }
    }
}

/// Applies `change` to every owned object in the fields of that name, and tells
/// whether it held for all of them.
pub(super) fn all_objects(record: &mut AecRecord, name: &str, mut change: impl FnMut(&mut AecRecord) -> bool) -> bool {
    record.fields.iter_mut().filter(|field| field.name == name).all(|field| match &mut field.value {
        AecValue::Object(object) | AecValue::Optional(Some(object)) => change(object),
        _ => true,
    })
}

/// Whether the object itself holds a point whose meaning is not known.
pub(super) fn has_unknown_point(record: &AecRecord) -> bool {
    record
        .fields
        .iter()
        .any(|field| field.name.is_empty() && matches!(field.value, AecValue::Point(point) if point != Vector3::ZERO))
}

/// Runs `change` on a copy and keeps it only when it could do all of it.
pub(super) fn transform_with(
    record: &mut AecRecord,
    transform: &Transform,
    change: impl FnOnce(&Motion<'_>, &mut AecRecord) -> bool,
) -> bool {
    let Some(motion) = Motion::of(transform) else {
        return false;
    };
    let mut moved = record.clone();
    let done = change(&motion, &mut moved);
    if done {
        *record = moved;
    }
    done
}
