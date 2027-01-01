//! Ellipse entity

use std::f64::consts::{PI, TAU};

use super::{Entity, EntityCommon};
use crate::types::{BoundingBox3D, Vector3};

/// An ellipse entity
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Ellipse {
    /// Common entity data
    pub common: EntityCommon,
    /// Center point of the ellipse
    pub center: Vector3,
    /// Major axis endpoint (relative to center)
    pub major_axis: Vector3,
    /// Ratio of minor axis to major axis
    pub minor_axis_ratio: f64,
    /// Start parameter (0 = start of ellipse)
    pub start_parameter: f64,
    /// End parameter (2π = full ellipse)
    pub end_parameter: f64,
    /// Normal vector
    pub normal: Vector3,
}

impl Ellipse {
    /// Create a new ellipse at the origin
    pub fn new() -> Self {
        Ellipse {
            common: EntityCommon::new(),
            center: Vector3::ZERO,
            major_axis: Vector3::UNIT_X,
            minor_axis_ratio: 0.5,
            start_parameter: 0.0,
            end_parameter: TAU,
            normal: Vector3::UNIT_Z,
        }
    }

    /// Create a new ellipse with center, major axis, and ratio
    pub fn from_center_axes(center: Vector3, major_axis: Vector3, minor_axis_ratio: f64) -> Self {
        Ellipse {
            center,
            major_axis,
            minor_axis_ratio,
            ..Self::new()
        }
    }

    /// Get the major axis length
    pub fn major_axis_length(&self) -> f64 {
        self.major_axis.length()
    }

    /// Get the minor axis length
    pub fn minor_axis_length(&self) -> f64 {
        self.major_axis_length() * self.minor_axis_ratio
    }

    /// World-space semi-minor axis in the direction of increasing parameter.
    pub(super) fn minor_axis(&self) -> Vector3 {
        self.normal.cross(&self.major_axis).normalize() * self.minor_axis_length()
    }

    /// Follow the positive sweep across zero, keeping a full turn intact.
    pub(crate) fn parameter_sweep(&self) -> f64 {
        let delta = self.end_parameter - self.start_parameter;
        if self.is_full() || delta >= TAU {
            return TAU;
        }
        if delta > 0.0 {
            return delta;
        }

        let sweep = delta.rem_euclid(TAU);
        // A whole turn can wrap to either side of zero. Account for rounding
        // in both parameters, which may each be several turns from zero.
        let roundoff = f64::EPSILON * (self.start_parameter.abs() + self.end_parameter.abs());
        if sweep <= roundoff || TAU - sweep <= roundoff {
            TAU
        } else {
            sweep
        }
    }

    /// Allow a positive full turn to be rounded in a DXF (for example, 6.283185307).
    pub fn is_full(&self) -> bool {
        (self.end_parameter - self.start_parameter - TAU).abs() <= 1e-8
    }
}

impl Default for Ellipse {
    fn default() -> Self {
        Self::new()
    }
}

impl Entity for Ellipse {
    fn common(&self) -> &EntityCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut EntityCommon {
        &mut self.common
    }

    fn bounding_box(&self) -> BoundingBox3D {
        let u = self.major_axis;
        let v = self.minor_axis();
        let sweep = self.parameter_sweep();
        if sweep >= TAU {
            let extent = Vector3::new(u.x.hypot(v.x), u.y.hypot(v.y), u.z.hypot(v.z));
            return BoundingBox3D::new(self.center - extent, self.center + extent);
        }

        let point = |t: f64| {
            let (sin, cos) = t.sin_cos();
            self.center + u * cos + v * sin
        };
        let mut bounds = BoundingBox3D::from_point(point(self.start_parameter));
        bounds.expand_to_include(point(self.end_parameter));
        // Each coordinate a cos(t) + b sin(t) peaks at atan2(b, a)
        // and reaches its minimum half a turn later.
        for (a, b) in [(u.x, v.x), (u.y, v.y), (u.z, v.z)] {
            let peak = b.atan2(a);
            for t in [peak, peak + PI] {
                if (t - self.start_parameter).rem_euclid(TAU) <= sweep {
                    bounds.expand_to_include(point(t));
                }
            }
        }
        bounds
    }

    fn translate(&mut self, offset: Vector3) {
        super::translate::translate_ellipse(self, offset);
    }

    fn entity_type(&self) -> &'static str {
        "ELLIPSE"
    }

    fn apply_transform(&mut self, transform: &crate::types::Transform) {
        super::transform::transform_ellipse(self, transform);
    }

    fn apply_mirror(&mut self, transform: &crate::types::Transform) {
        super::mirror::mirror_ellipse(self, transform);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ellipse_creation() {
        let ellipse = Ellipse::new();
        assert_eq!(ellipse.center, Vector3::ZERO);
        assert_eq!(ellipse.entity_type(), "ELLIPSE");
    }

    #[test]
    fn test_ellipse_axis_lengths() {
        let ellipse = Ellipse::from_center_axes(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0), 0.5);
        assert_eq!(ellipse.major_axis_length(), 10.0);
        assert_eq!(ellipse.minor_axis_length(), 5.0);
    }
}
