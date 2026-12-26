use std::collections::HashMap;

use crate::entities::{AcisData, AcisVersion};
use crate::error::Result;
use crate::objects::*;
use crate::types::{Handle, Vector2, Vector3};

use super::{parse_dxf_handle, SectionReader};

/// The subclass of an action body that holds its action's parameters and
/// values (the annotation action body's layout before R2013).
const PARAM_BASED_BODY: &str = "AcDbAssocParamBasedActionBody";

#[derive(Default)]
struct AssocDxfRecord {
    handle: Handle,
    owner: Handle,
    reactors: Vec<Handle>,
    xdictionary_handle: Option<Handle>,
    sections: HashMap<String, Vec<(i32, String)>>,
    /// Value parameters whose empty and handle values could not be told
    /// apart; see `read_value_param`.
    ambiguous_value_params: std::cell::Cell<usize>,
}

impl AssocDxfRecord {
    fn values(&self, section: &str, code: i32) -> Vec<&str> {
        use crate::io::dxf::GroupCodeValueType;
        // Numeric groups are right-aligned with spaces; only string groups
        // keep their whitespace.
        let preserve_whitespace = matches!(
            GroupCodeValueType::from_raw_code(code),
            GroupCodeValueType::String | GroupCodeValueType::None
        );
        self.sections
            .get(section)
            .into_iter()
            .flatten()
            .filter(|(item_code, _)| *item_code == code)
            .map(|(_, value)| {
                if preserve_whitespace {
                    value.as_str()
                } else {
                    value.trim()
                }
            })
            .collect()
    }

    fn i32(&self, section: &str, code: i32, index: usize) -> i32 {
        self.values(section, code)
            .get(index)
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_default()
    }

    fn i16(&self, section: &str, code: i32, index: usize) -> i16 {
        self.i32(section, code, index) as i16
    }

    fn byte(&self, section: &str, code: i32, index: usize) -> u8 {
        self.i32(section, code, index) as u8
    }

    fn bool(&self, section: &str, code: i32, index: usize) -> bool {
        self.i32(section, code, index) != 0
    }

    fn f64(&self, section: &str, code: i32, index: usize) -> f64 {
        self.values(section, code)
            .get(index)
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_default()
    }

    fn text(&self, section: &str, code: i32, index: usize) -> String {
        self.values(section, code)
            .get(index)
            .copied()
            .unwrap_or_default()
            .to_string()
    }

    fn handle(&self, section: &str, code: i32, index: usize) -> Handle {
        self.values(section, code)
            .get(index)
            .map(|value| parse_dxf_handle(value))
            .unwrap_or(Handle::NULL)
    }

    fn point(&self, section: &str, code: i32, index: usize) -> Vector3 {
        Vector3::new(
            self.f64(section, code, index),
            self.f64(section, code + 10, index),
            self.f64(section, code + 20, index),
        )
    }
}

struct AssocCursor<'a> {
    entries: &'a [(i32, String)],
    position: usize,
    ambiguous_value_params: &'a std::cell::Cell<usize>,
}

impl<'a> AssocCursor<'a> {
    fn new(record: &'a AssocDxfRecord, section: &str) -> Self {
        Self {
            entries: record
                .sections
                .get(section)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            position: 0,
            ambiguous_value_params: &record.ambiguous_value_params,
        }
    }

    fn next(&mut self, code: i32) -> Option<&'a str> {
        while let Some((item_code, value)) = self.entries.get(self.position) {
            self.position += 1;
            if *item_code == code {
                return Some(value);
            }
        }
        None
    }

    fn i32(&mut self, code: i32) -> i32 {
        self.next(code)
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_default()
    }

    fn i64(&mut self, code: i32) -> i64 {
        self.next(code)
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_default()
    }

    fn i16(&mut self, code: i32) -> i16 {
        self.i32(code) as i16
    }

    fn bool(&mut self, code: i32) -> bool {
        self.i32(code) != 0
    }

    fn f64(&mut self, code: i32) -> f64 {
        self.next(code)
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_default()
    }

    fn text(&mut self, code: i32) -> String {
        self.next(code).unwrap_or_default().to_string()
    }

    fn handle(&mut self, code: i32) -> Handle {
        self.next(code)
            .map(parse_dxf_handle)
            .unwrap_or(Handle::NULL)
    }

    fn point3(&mut self, code: i32) -> Vector3 {
        Vector3::new(self.f64(code), self.f64(code + 10), self.f64(code + 20))
    }

    fn peek_code(&self) -> Option<i32> {
        self.entries.get(self.position).map(|entry| entry.0)
    }

    /// Groups left to read. An item takes at least one, so a count read
    /// from the file is capped by this before allocating for it.
    fn remaining(&self) -> usize {
        self.entries.len().saturating_sub(self.position)
    }

    /// A count read from the file, capped by the groups left.
    fn count(&mut self, code: i32) -> usize {
        (self.i32(code).max(0) as usize).min(self.remaining())
    }

    /// A count and that many integers.
    fn i32_list(&mut self, code: i32) -> Vec<i32> {
        (0..self.count(code)).map(|_| self.i32(code)).collect()
    }

    fn consecutive_handles(&mut self, code: i32) -> Vec<Handle> {
        let mut values = Vec::new();
        while self.peek_code() == Some(code) {
            values.push(self.handle(code));
        }
        values
    }

    fn consecutive_text(&mut self, code: i32) -> Vec<String> {
        let mut values = Vec::new();
        while self.peek_code() == Some(code) {
            values.push(self.text(code));
        }
        values
    }
}

fn read_eval(
    cursor: &mut AssocCursor<'_>,
    handle_values_remaining: Option<usize>,
) -> AssocEvalVariant {
    if cursor.peek_code().is_none() {
        return AssocEvalVariant::default();
    }
    let code = if cursor.peek_code() == Some(70) {
        let marker = cursor
            .entries
            .get(cursor.position)
            .and_then(|entry| entry.1.trim().parse::<i16>().ok());
        let next_code = cursor
            .entries
            .get(cursor.position + 1)
            .map(|entry| entry.0 as i16);
        if marker.is_some() && marker == next_code {
            cursor.i16(70)
        } else {
            70
        }
    } else {
        cursor.peek_code().unwrap_or_default() as i16
    };
    if let Some(handle_values_remaining) = handle_values_remaining.filter(|_| code == 330) {
        let followed_by_variable_handle = cursor
            .entries
            .get(cursor.position + 1)
            .is_some_and(|(code, _)| *code == 330);
        if handle_values_remaining == 0 || !followed_by_variable_handle {
            return AssocEvalVariant::default();
        }
    }
    let value = match code {
        i16::MIN..=-1 | 5 | 105 | 320..=369 | 390..=399 => {
            AssocEvalValue::Handle(cursor.handle(code as i32))
        }
        0..=9 | 100..=102 | 300..=309 | 410..=419 | 430..=439 | 470..=479 | 999 | 1000..=1009 => {
            AssocEvalValue::Text(cursor.text(code as i32))
        }
        38..=59 | 140..=149 | 460..=469 | 1040..=1042 => {
            AssocEvalValue::Real(cursor.f64(code as i32))
        }
        60..=79 | 170..=179 | 270..=279 | 370..=389 | 400..=409 | 1070 => {
            AssocEvalValue::Short(cursor.i16(code as i32))
        }
        80..=99 | 420..=429 | 440..=459 | 1071 => AssocEvalValue::Long(cursor.i32(code as i32)),
        280..=289 => AssocEvalValue::Byte(cursor.i32(code as i32) as u8),
        _ => AssocEvalValue::None,
    };
    AssocEvalVariant { code, value }
}

/// Reads one `AcDbAssocValueParam`.
///
/// Native DXF writes each variable as its value alone, at the value's own
/// group code, followed by the variable's `330` handle; an empty value writes
/// nothing. A handle value written at `330` therefore looks exactly like the
/// next variable's own handle, and only the total handle count says how many
/// such values there are, not which variables own them.
///
/// This read is lossy when a parameter mixes empty values with handle values
/// at `330`: the handle values go to the earliest candidate variables, which
/// is wrong for e.g. `[empty, handle]`. Such parameters are counted on the
/// record and reported as a warning by `read_associative_object_dxf`.
fn read_value_param(cursor: &mut AssocCursor<'_>) -> AssocValueParam {
    let class_version = cursor.i32(90);
    let name = cursor.text(1);
    let unit_type = cursor.i32(90);
    let count = cursor.i32(90).max(0).min(100_000);
    let tail = &cursor.entries[cursor.position..];
    // Each variable and the controlled dependency require one handle; any
    // additional handles are values. The next parameter starts with 90, 1.
    let end = tail
        .windows(2)
        .position(|pair| pair[0].0 == 90 && pair[1].0 == 1)
        .unwrap_or(tail.len());
    let mut handle_values_remaining = tail[..end]
        .iter()
        .filter(|(code, _)| (330..=369).contains(code))
        .count()
        .saturating_sub(count as usize + 1);
    let mut variables = Vec::with_capacity(count as usize);
    // Variables whose slot starts at 330 are either empty or hold a handle
    // value there; the split is only certain when all or none of them do.
    // ponytail: also flags some layouts a full search would decode uniquely;
    // enumerate the decodings if a false warning ever matters.
    let mut slots_at_330 = 0;
    let mut handle_values_at_330 = 0;
    for _ in 0..count {
        let starts_at_330 = cursor.peek_code() == Some(330);
        let value = read_eval(cursor, Some(handle_values_remaining));
        if (330..=369).contains(&value.code) && matches!(value.value, AssocEvalValue::Handle(_)) {
            handle_values_remaining = handle_values_remaining.saturating_sub(1);
        }
        if starts_at_330 {
            slots_at_330 += 1;
            if matches!(value.value, AssocEvalValue::Handle(_)) {
                handle_values_at_330 += 1;
            }
        }
        variables.push(AssocValueParamVariable {
            value,
            handle: cursor.handle(330),
        });
    }
    if handle_values_at_330 > 0 && handle_values_at_330 < slots_at_330 {
        cursor
            .ambiguous_value_params
            .set(cursor.ambiguous_value_params.get() + 1);
    }
    AssocValueParam {
        class_version,
        name,
        unit_type,
        variables,
        controlled_object_dependency: cursor.handle(330),
    }
}

fn read_dependency(record: &AssocDxfRecord) -> AssocDependency {
    let mut cursor = AssocCursor::new(record, "AcDbAssocDependency");
    let class_version = cursor.i16(90);
    let status = cursor.i32(90);
    let is_read_dependency = cursor.bool(290);
    let is_write_dependency = cursor.bool(290);
    let is_attached_to_object = cursor.bool(290);
    let is_delegating_to_owning_action = cursor.bool(290);
    let order = cursor.i32(90);
    let dependent_on = cursor.handle(330);
    let has_name = cursor.bool(290);
    let name = has_name.then(|| cursor.text(1));
    AssocDependency {
        class_version,
        status,
        is_read_dependency,
        is_write_dependency,
        is_attached_to_object,
        is_delegating_to_owning_action,
        order,
        dependent_on,
        name,
        read_dependency: cursor.handle(330),
        node: cursor.handle(330),
        dependency_body: cursor.handle(360),
        dependency_body_id: cursor.i32(90),
    }
}

fn read_constraint_common(
    cursor: &mut AssocCursor<'_>,
    dxf_version: crate::types::DxfVersion,
) -> AssocConstraintNode {
    let node_id = cursor.i32(90);
    let status_before = dxf_version < crate::types::DxfVersion::AC1027;
    let mut status = if status_before {
        cursor.i32(70) as u8
    } else {
        0
    };
    let connection_count = cursor.i32(90).max(0).min(100_000);
    let mut connections = Vec::with_capacity(connection_count as usize);
    for _ in 0..connection_count {
        connections.push(cursor.i32(90));
    }
    if !status_before {
        status = cursor.i32(70) as u8;
    }
    AssocConstraintNode {
        node_id,
        status,
        connections,
        class_name: String::new(),
        registry_flag: false,
        data: AssocConstraintNodeData::None,
    }
}

fn read_constraint_root(cursor: &mut AssocCursor<'_>) -> AssocConstraintNode {
    let node_id = cursor.i32(90);
    let connection_count = cursor.i32(90).max(0).min(100_000);
    let mut connections = Vec::with_capacity(connection_count as usize);
    for _ in 0..connection_count {
        connections.push(cursor.i32(90));
    }
    AssocConstraintNode {
        node_id,
        status: cursor.i32(290) as u8,
        connections,
        class_name: String::new(),
        registry_flag: false,
        data: AssocConstraintNodeData::None,
    }
}

fn read_constraint_geometry(cursor: &mut AssocCursor<'_>) -> (i32, bool, bool) {
    (cursor.i32(90), cursor.bool(290), cursor.bool(290))
}

fn read_explicit_constraint(cursor: &mut AssocCursor<'_>) -> (i32, bool, bool, Handle, Handle) {
    let (owner_id, is_implied, is_active) = read_constraint_geometry(cursor);
    (
        owner_id,
        is_implied,
        is_active,
        cursor.handle(340),
        cursor.handle(340),
    )
}

fn is_dxf_plain_geometrical_constraint(class_name: &str) -> bool {
    matches!(
        class_name.to_ascii_uppercase().as_str(),
        "ACCENTERPOINTCONSTRAINT"
            | "ACCOLINEARCONSTRAINT"
            | "ACCONCENTRICCONSTRAINT"
            | "ACEQUALCURVATURECONSTRAINT"
            | "ACEQUALDISTANCECONSTRAINT"
            | "ACEQUALHELPPARAMETERCONSTRAINT"
            | "ACEQUALLENGTHCONSTRAINT"
            | "ACEQUALRADIUSCONSTRAINT"
            | "ACFIXEDCONSTRAINT"
            | "ACMIDPOINTCONSTRAINT"
            | "ACNORMALCONSTRAINT"
            | "ACPERPENDICULARCONSTRAINT"
            | "ACPOINTCOINCIDENCECONSTRAINT"
            | "ACPOINTCURVECONSTRAINT"
            | "ACSYMMETRICCONSTRAINT"
            | "ACTANGENTCONSTRAINT"
    )
}

fn read_constraint_data(
    cursor: &mut AssocCursor<'_>,
    class_name: &str,
    circle_reserved: bool,
) -> AssocConstraintNodeData {
    match class_name.to_ascii_uppercase().as_str() {
        "ACG2SMOOTHCONSTRAINT" => {
            let (owner_id, is_implied, is_active) = read_constraint_geometry(cursor);
            let count = cursor.i32(90).max(0).min(100_000);
            let mut owned_constraint_ids = Vec::with_capacity(count as usize);
            for _ in 0..count {
                owned_constraint_ids.push(cursor.i32(90));
            }
            AssocConstraintNodeData::Composite {
                owner_id,
                is_implied,
                is_active,
                owned_constraint_ids,
            }
        }
        "ACHELPPARAMETER" => AssocConstraintNodeData::HelpParameter {
            value: cursor.f64(40),
            reserved: cursor.bool(290),
        },
        "ACCONSTRAINEDCIRCLE" => AssocConstraintNodeData::Circle {
            geometry_dependency: cursor.handle(330),
            geometry_node_id: cursor.i32(90),
            center: cursor.point3(10),
            normal: cursor.point3(10),
            direction: cursor.point3(10),
            radius: cursor.f64(40),
            start_parameter: cursor.f64(40),
            end_parameter: cursor.f64(40),
            reserved: if circle_reserved { cursor.f64(40) } else { 0.0 },
        },
        "ACCONSTRAINEDARC" => AssocConstraintNodeData::Arc {
            geometry_dependency: cursor.handle(330),
            geometry_node_id: cursor.i32(90),
            center: cursor.point3(10),
            normal: cursor.point3(10),
            direction: cursor.point3(10),
            radius: cursor.f64(40),
            start_parameter: cursor.f64(40),
            end_parameter: cursor.f64(40),
            reserved: if circle_reserved { cursor.f64(40) } else { 0.0 },
            start_point: cursor.point3(10),
            end_point: cursor.point3(11),
        },
        "ACCONSTRAINEDIMPLICITPOINT" => {
            let geometry_dependency = cursor.handle(330);
            let geometry_node_id = cursor.i32(90);
            let point = (!geometry_dependency.is_null() && cursor.peek_code() == Some(10))
                .then(|| cursor.point3(10));
            AssocConstraintNodeData::ImplicitPoint {
                geometry_dependency,
                geometry_node_id,
                point,
                point_type: cursor.i32(280) as u8,
                point_index: cursor.i32(90),
                curve_id: cursor.i32(90),
            }
        }
        "ACCONSTRAINEDPOINT" => {
            let geometry_dependency = cursor.handle(330);
            let geometry_node_id = cursor.i32(90);
            let point = (!geometry_dependency.is_null() && cursor.peek_code() == Some(10))
                .then(|| cursor.point3(10));
            AssocConstraintNodeData::Point {
                geometry_dependency,
                geometry_node_id,
                point,
            }
        }
        "ACCONSTRAINEDRIGIDSET" => {
            let geometry_dependency = cursor.handle(330);
            let geometry_node_id = cursor.i32(90);
            let reserved = cursor.bool(290);
            let mut transform = [0.0; 16];
            for value in &mut transform {
                *value = cursor.f64(40);
            }
            let count = cursor.i32(90).max(0).min(100_000);
            let mut geometry_ids = Vec::with_capacity(count as usize);
            for _ in 0..count {
                geometry_ids.push(cursor.i32(90));
            }
            AssocConstraintNodeData::RigidSet {
                geometry_dependency,
                geometry_node_id,
                reserved,
                transform,
                geometry_ids,
            }
        }
        "ACCONSTRAINEDLINE"
        | "ACCONSTRAINEDCONSTRUCTIONLINE"
        | "ACCONSTRAINED2POINTSCONSTRUCTIONLINE"
        | "ACCONSTRAINEDDATUMLINE" => AssocConstraintNodeData::Line {
            geometry_dependency: cursor.handle(330),
            geometry_node_id: cursor.i32(90),
            point: cursor.point3(10),
            direction: cursor.point3(10),
        },
        "ACCONSTRAINEDBOUNDEDLINE" => AssocConstraintNodeData::BoundedLine {
            geometry_dependency: cursor.handle(330),
            geometry_node_id: cursor.i32(90),
            point: cursor.point3(10),
            direction: cursor.point3(10),
            is_ray: cursor.bool(290),
            start_point: cursor.point3(10),
            end_point: cursor.point3(11),
        },
        "ACANGLECONSTRAINT" | "AC3POINTANGLECONSTRAINT" => {
            let (owner_id, is_implied, is_active, value_dependency, dimension_dependency) =
                read_explicit_constraint(cursor);
            AssocConstraintNodeData::Angle {
                owner_id,
                is_implied,
                is_active,
                value_dependency,
                dimension_dependency,
                sector_type: cursor.i32(280) as u8,
            }
        }
        "ACPARALLELCONSTRAINT" | "ACHORIZONTALCONSTRAINT" | "ACVERTICALCONSTRAINT" => {
            let (owner_id, is_implied, is_active) = read_constraint_geometry(cursor);
            AssocConstraintNodeData::Parallel {
                owner_id,
                is_implied,
                is_active,
                datum_line_index: (!class_name.eq_ignore_ascii_case("AcParallelConstraint"))
                    .then(|| cursor.i32(90)),
            }
        }
        "ACDISTANCECONSTRAINT" => {
            let (owner_id, is_implied, is_active, value_dependency, dimension_dependency) =
                read_explicit_constraint(cursor);
            let direction_type = cursor.i32(280) as u8;
            AssocConstraintNodeData::Distance {
                owner_id,
                is_implied,
                is_active,
                value_dependency,
                dimension_dependency,
                direction_type,
                distance: (direction_type != 0).then(|| cursor.point3(10)),
            }
        }
        "ACRADIUSDIAMETERCONSTRAINT" => {
            let (owner_id, is_implied, is_active, value_dependency, dimension_dependency) =
                read_explicit_constraint(cursor);
            AssocConstraintNodeData::RadiusDiameter {
                owner_id,
                is_implied,
                is_active,
                value_dependency,
                dimension_dependency,
                mode: cursor.i32(280) as u8,
            }
        }
        "ACCONSTRAINEDELLIPSE" => AssocConstraintNodeData::Ellipse {
            geometry_dependency: cursor.handle(330),
            geometry_node_id: cursor.i32(90),
            center: cursor.point3(10),
            major_axis: cursor.point3(11),
            axis_ratio: cursor.f64(40),
        },
        "ACCONSTRAINEDBOUNDEDELLIPSE" => AssocConstraintNodeData::BoundedEllipse {
            geometry_dependency: cursor.handle(330),
            geometry_node_id: cursor.i32(90),
            center: cursor.point3(10),
            major_axis: cursor.point3(11),
            axis_ratio: cursor.f64(40),
            start_point: cursor.point3(10),
            end_point: cursor.point3(11),
        },
        "ACCONSTRAINEDSPLINE" => {
            let geometry_dependency = cursor.handle(330);
            let geometry_node_id = cursor.i32(90);
            let rational = cursor.bool(70);
            let periodic = cursor.bool(70);
            let degree = cursor.i32(90);
            let knot_tolerance = cursor.f64(40);
            let knot_count = cursor.i32(90).max(0).min(100_000);
            let knot_physical_length = cursor.i32(90);
            let knot_grow_length = cursor.i32(90);
            let mut knots = Vec::with_capacity(knot_count as usize);
            for _ in 0..knot_count {
                knots.push(cursor.f64(40));
            }
            let weight_count = cursor.i32(90).max(0).min(100_000);
            let weight_physical_length = cursor.i32(90);
            let weight_grow_length = cursor.i32(90);
            let mut weights = Vec::with_capacity(weight_count as usize);
            for _ in 0..weight_count {
                weights.push(cursor.f64(40));
            }
            let control_point_count = cursor.i32(90).max(0).min(100_000);
            let control_point_physical_length = cursor.i32(90);
            let control_point_grow_length = cursor.i32(90);
            let mut control_points = Vec::with_capacity(control_point_count as usize);
            for _ in 0..control_point_count {
                control_points.push(cursor.point3(10));
            }
            let implicit_point_count = cursor.i32(90).max(0).min(100_000);
            let mut implicit_point_ids = Vec::with_capacity(implicit_point_count as usize);
            for _ in 0..implicit_point_count {
                implicit_point_ids.push(cursor.i32(90));
            }
            AssocConstraintNodeData::Spline {
                geometry_dependency,
                geometry_node_id,
                rational,
                periodic,
                degree,
                knot_tolerance,
                knot_physical_length,
                knot_grow_length,
                knots,
                weight_physical_length,
                weight_grow_length,
                weights,
                control_point_physical_length,
                control_point_grow_length,
                control_points,
                implicit_point_ids,
            }
        }
        _ if is_dxf_plain_geometrical_constraint(class_name) => {
            let (owner_id, is_implied, is_active) = read_constraint_geometry(cursor);
            AssocConstraintNodeData::Geometrical {
                owner_id,
                is_implied,
                is_active,
            }
        }
        _ => AssocConstraintNodeData::None,
    }
}

fn read_action(record: &AssocDxfRecord) -> AssocAction {
    let mut cursor = AssocCursor::new(record, "AcDbAssocAction");
    let class_version = cursor.i16(90);
    let geometry_status = cursor.i32(90);
    let owning_network = cursor.handle(330);
    let action_body = cursor.handle(360);
    let action_index = cursor.i32(90);
    let max_dependency_index = cursor.i32(90);
    let count = cursor.i32(90).max(0).min(100_000);
    let mut dependencies = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let mut dependency = Handle::NULL;
        let mut is_owned = false;
        while let Some((code, value)) = cursor.entries.get(cursor.position) {
            cursor.position += 1;
            if *code == 330 || *code == 360 {
                dependency = parse_dxf_handle(value);
                is_owned = *code == 360;
                break;
            }
        }
        dependencies.push(AssocActionDependency {
            is_owned,
            dependency,
        });
    }
    let mut owned_parameters = Vec::new();
    let mut values = Vec::new();
    if class_version > 1 {
        let _zero = cursor.i16(90);
        let count = cursor.i32(90).max(0).min(100_000);
        owned_parameters.reserve(count as usize);
        for _ in 0..count {
            owned_parameters.push(cursor.handle(360));
        }
        let _zero = cursor.i16(90);
        let count = cursor.i32(90).max(0).min(100_000);
        values.reserve(count as usize);
        for _ in 0..count {
            values.push(read_value_param(&mut cursor));
        }
    }
    AssocAction {
        class_version,
        geometry_status,
        owning_network,
        action_body,
        action_index,
        max_dependency_index,
        dependencies,
        owned_parameters,
        values,
    }
}

fn skip_action(cursor: &mut AssocCursor<'_>) {
    let class_version = cursor.i16(90);
    let _geometry_status = cursor.i32(90);
    let _owning_network = cursor.handle(330);
    let _action_body = cursor.handle(360);
    let _action_index = cursor.i32(90);
    let _max_dependency_index = cursor.i32(90);
    let count = cursor.i32(90).max(0).min(100_000);
    for _ in 0..count {
        if cursor.peek_code() == Some(360) {
            let _dependency = cursor.handle(360);
        } else {
            let _dependency = cursor.handle(330);
        }
    }
    if class_version > 1 {
        let _zero = cursor.i16(90);
        let owned_count = cursor.i32(90).max(0).min(100_000);
        for _ in 0..owned_count {
            let _parameter = cursor.handle(360);
        }
        let _zero = cursor.i16(90);
        let value_count = cursor.i32(90).max(0).min(100_000);
        for _ in 0..value_count {
            let _value = read_value_param(cursor);
        }
    }
}

fn read_edge_curve(record: &AssocDxfRecord) -> Vec<AssocCurveValue> {
    let Some(pairs) = record.sections.get("AcDbAssocEdgeActionParam") else {
        return Vec::new();
    };
    let Some(start) = pairs
        .iter()
        .enumerate()
        .filter(|(_, (code, _))| *code == 90)
        .nth(1)
        .map(|(index, _)| index + 1)
    else {
        return Vec::new();
    };
    let number = |value: &str| value.trim().parse::<f64>().unwrap_or(0.0);
    let mut curve = Vec::new();
    let mut index = start;
    while index < pairs.len() {
        let (code, value) = &pairs[index];
        match code {
            70 => curve.push(AssocCurveValue::Bool(number(value) != 0.0)),
            90 => curve.push(AssocCurveValue::Int(value.trim().parse().unwrap_or(0))),
            40 => curve.push(AssocCurveValue::Real(number(value))),
            10 => {
                let coordinate = |offset: usize, expected: i32| {
                    pairs
                        .get(index + offset)
                        .filter(|(code, _)| *code == expected)
                        .map(|(_, value)| number(value))
                };
                let y = coordinate(1, 20);
                let z = coordinate(2, 30);
                curve.push(AssocCurveValue::Point(Vector3::new(
                    number(value),
                    y.unwrap_or(0.0),
                    z.unwrap_or(0.0),
                )));
                index += usize::from(y.is_some()) + usize::from(z.is_some());
            }
            _ => {}
        }
        index += 1;
    }
    curve
}

fn read_action_param(record: &AssocDxfRecord) -> AssocActionParam {
    let mut cursor = AssocCursor::new(record, "AcDbAssocActionParam");
    let is_r2013 = cursor.i16(90);
    let version = if cursor
        .entries
        .get(cursor.position)
        .map(|entry| entry.0 == 90)
        .unwrap_or(false)
    {
        cursor.i32(90)
    } else {
        0
    };
    AssocActionParam {
        is_r2013,
        version,
        name: cursor.text(1),
    }
}

/// With `annotation`, a body without values ends with the version and the
/// dependency of the annotation action it belongs to.
fn read_parameter_body(record: &AssocDxfRecord, annotation: bool) -> AssocParamBasedActionBody {
    let mut cursor = AssocCursor::new(record, PARAM_BASED_BODY);
    let version = cursor.i32(90);
    let minor = cursor.i32(90);
    let count = cursor.i32(90).max(0).min(100_000);
    let mut dependencies = Vec::with_capacity(count as usize);
    for _ in 0..count {
        dependencies.push(cursor.handle(360));
    }
    let marker = cursor.i32(90);
    let count = cursor.i32(90).max(0).min(100_000);
    let (empty_value_marker, dependency) = if annotation && count == 0 {
        (cursor.i32(90), cursor.handle(330))
    } else {
        (0, Handle::NULL)
    };
    let mut values = Vec::with_capacity(count as usize);
    for _ in 0..count {
        values.push(read_value_param(&mut cursor));
    }
    AssocParamBasedActionBody {
        version,
        minor,
        dependencies,
        marker,
        values,
        empty_value_marker,
        dependency,
    }
}

/// An annotation action body's base: the action body version, then the
/// parameter-based body (the layout before R2013) or the annotation's
/// version and dependency (from R2013).
fn read_annotation_base(record: &AssocDxfRecord) -> AssocAnnotationBase {
    let action_body = AssocActionBody {
        version: record.i32("AcDbAssocActionBody", 90, 0),
    };
    if record.sections.contains_key(PARAM_BASED_BODY) {
        return AssocAnnotationBase {
            action_body,
            parameter_body: read_parameter_body(record, true),
            ..AssocAnnotationBase::default()
        };
    }
    AssocAnnotationBase {
        action_body,
        version: record.i16("AcDbAssocActionBody", 90, 1),
        dependency: record.handle("AcDbAssocActionBody", 330, 0),
        parameter_body: AssocParamBasedActionBody::default(),
    }
}

/// A body parameter with the body it keeps, if any: SAT lines (1, a long one
/// goes on in 3) after a format version (70). A DXF this crate wrote before
/// has them in a subclass of their own.
fn read_asm_body(
    record: &AssocDxfRecord,
    single_dependency: AssocSingleDependencyActionParam,
) -> AssocAsmBodyActionParam {
    let section = ["AcDbModelerGeometry", "AcDbAssocAsmBodyActionParam"]
        .into_iter()
        .find(|name| record.sections.contains_key(*name))
        .unwrap_or_default();
    let mut sat = String::new();
    for (code, value) in record.sections.get(section).into_iter().flatten() {
        if *code == 1 && !sat.is_empty() {
            sat.push('\n');
        }
        if matches!(*code, 1 | 3) {
            sat.push_str(value);
        }
    }
    let mut value = AssocAsmBodyActionParam {
        single_dependency,
        ..AssocAsmBodyActionParam::default()
    };
    if !sat.is_empty() {
        if record.i16(section, 70, 0) == 1 {
            sat = AcisData::decode_sat_binary(&sat);
        }
        value.acis_data = AcisData {
            version: AcisVersion::Version1,
            sat_data: AcisData::strip_sat_terminator(&sat),
            ..AcisData::new()
        };
    }
    value
}

fn read_compound(record: &AssocDxfRecord) -> AssocCompoundActionParam {
    let mut cursor = AssocCursor::new(record, "AcDbAssocCompoundActionParam");
    let class_version = cursor.i16(90);
    let status = cursor.i16(90);
    let count = cursor.i32(90).max(0).min(100_000);
    let mut parameters = Vec::with_capacity(count as usize);
    for _ in 0..count {
        parameters.push(cursor.handle(360));
    }
    let child_parameter = (cursor.position < cursor.entries.len()).then(|| {
        let child_status = cursor.i16(90);
        let id = cursor.i32(90);
        let parameter = cursor.handle(330);
        let (secondary_parameter, marker, tertiary_parameter) = if id != 0 {
            (cursor.handle(330), cursor.i32(90), cursor.handle(330))
        } else {
            (Handle::NULL, 0, Handle::NULL)
        };
        AssocChildParameter {
            status: child_status,
            id,
            parameter,
            secondary_parameter,
            marker,
            tertiary_parameter,
        }
    });
    AssocCompoundActionParam {
        action_param: read_action_param(record),
        class_version,
        status,
        parameters,
        child_parameter,
    }
}

fn surface_kind(name: &str) -> Option<AssocSurfaceActionKind> {
    Some(match name {
        "ASSOCPLANESURFACEACTIONBODY" => AssocSurfaceActionKind::Plane,
        "ASSOCEXTENDSURFACEACTIONBODY" => AssocSurfaceActionKind::Extend,
        "ASSOCEXTRUDEDSURFACEACTIONBODY" => AssocSurfaceActionKind::Extruded,
        "ASSOCLOFTEDSURFACEACTIONBODY" => AssocSurfaceActionKind::Lofted,
        "ASSOCNETWORKSURFACEACTIONBODY" => AssocSurfaceActionKind::Network,
        "ASSOCOFFSETSURFACEACTIONBODY" => AssocSurfaceActionKind::Offset,
        "ASSOCREVOLVEDSURFACEACTIONBODY" => AssocSurfaceActionKind::Revolved,
        "ASSOCTRIMSURFACEACTIONBODY" => AssocSurfaceActionKind::Trim,
        "ASSOCBLENDSURFACEACTIONBODY" => AssocSurfaceActionKind::Blend,
        "ASSOCPATCHSURFACEACTIONBODY" => AssocSurfaceActionKind::Patch,
        "ASSOCFILLETSURFACEACTIONBODY" => AssocSurfaceActionKind::Fillet,
        "ASSOCSWEPTSURFACEACTIONBODY" => AssocSurfaceActionKind::Swept,
        "ASSOCEDGECHAMFERACTIONBODY" => AssocSurfaceActionKind::EdgeChamfer,
        "ASSOCEDGEFILLETACTIONBODY" => AssocSurfaceActionKind::EdgeFillet,
        _ => return None,
    })
}

fn surface_section(kind: AssocSurfaceActionKind) -> &'static str {
    match kind {
        AssocSurfaceActionKind::Plane => "AcDbAssocPlaneSurfaceActionBody",
        AssocSurfaceActionKind::Extend => "AcDbAssocExtendSurfaceActionBody",
        AssocSurfaceActionKind::Extruded => "AcDbAssocExtrudedSurfaceActionBody",
        AssocSurfaceActionKind::Lofted => "AcDbAssocLoftedSurfaceActionBody",
        AssocSurfaceActionKind::Network => "AcDbAssocNetworkSurfaceActionBody",
        AssocSurfaceActionKind::Offset => "AcDbAssocOffsetSurfaceActionBody",
        AssocSurfaceActionKind::Revolved => "AcDbAssocRevolvedSurfaceActionBody",
        AssocSurfaceActionKind::Trim => "AcDbAssocTrimSurfaceActionBody",
        AssocSurfaceActionKind::Blend => "AcDbAssocBlendSurfaceActionBody",
        AssocSurfaceActionKind::Patch => "AcDbAssocPatchSurfaceActionBody",
        AssocSurfaceActionKind::Fillet => "AcDbAssocFilletSurfaceActionBody",
        AssocSurfaceActionKind::Swept => "AcDbAssocSweptSurfaceActionBody",
        AssocSurfaceActionKind::EdgeChamfer => "AcDbAssocEdgeChamferActionBody",
        AssocSurfaceActionKind::EdgeFillet => "AcDbAssocEdgeFilletActionBody",
    }
}

fn read_surface(record: &AssocDxfRecord, kind: AssocSurfaceActionKind) -> AssocSurfaceActionBody {
    let action_body = AssocActionBody {
        version: record.i32("AcDbAssocActionBody", 90, 0),
    };
    let parameter_body = read_parameter_body(record, false);
    let surface_body = AssocSurfaceBody {
        version: record.i32("AcDbAssocSurfaceActionBody", 90, 0),
        dependency: record.handle("AcDbAssocSurfaceActionBody", 330, 0),
        is_semi_associative: record.bool("AcDbAssocSurfaceActionBody", 290, 0),
        marker: record.i32("AcDbAssocSurfaceActionBody", 90, 1),
        is_semi_override: record.bool("AcDbAssocSurfaceActionBody", 290, 1),
        grip_status: record.i16("AcDbAssocSurfaceActionBody", 70, 0),
    };
    let section = surface_section(kind);
    let mut value = AssocSurfaceActionBody {
        kind,
        action_body,
        parameter_body,
        surface_body,
        path_status: record.i32("AcDbAssocPathBasedSurfaceActionBody", 90, 0),
        class_version: record.i32(section, 90, 0),
        ..AssocSurfaceActionBody::default()
    };
    match kind {
        AssocSurfaceActionKind::Extend => value.option = record.byte(section, 280, 0),
        AssocSurfaceActionKind::Offset => value.flags[0] = record.bool(section, 290, 0),
        AssocSurfaceActionKind::Trim => {
            value.flags[0] = record.bool(section, 290, 0);
            value.flags[1] = record.bool(section, 290, 1);
            value.distance = record.f64(section, 40, 0);
        }
        AssocSurfaceActionKind::Blend => {
            for index in 0..5 {
                value.flags[index] = record.bool(section, 290 + index as i32, 0);
            }
            value.status = record.i16(section, 72, 0);
            value.secondary_status = record.i16(section, 73, 0);
        }
        AssocSurfaceActionKind::Fillet => {
            value.status = record.i16(section, 70, 0);
            value.first_point =
                Vector2::new(record.f64(section, 10, 0), record.f64(section, 20, 0));
            value.second_point =
                Vector2::new(record.f64(section, 10, 1), record.f64(section, 20, 1));
        }
        _ => {}
    }
    value
}

fn read_array_parameters(record: &AssocDxfRecord) -> AssocArrayParameters {
    let section = "AcDbAssocArrayCommonParameters";
    let mut cursor = AssocCursor::new(record, section);
    let version = cursor.i32(90);
    let count = cursor.i32(90).max(0).min(100_000);
    let class_name = cursor.text(1);
    let items = (0..count).map(|_| read_array_item(&mut cursor)).collect();
    AssocArrayParameters {
        version,
        class_name,
        items,
        item_count: cursor.i32(90),
        row_count: cursor.i32(90),
        level_count: cursor.i32(90),
    }
}

fn read_array_item(cursor: &mut AssocCursor<'_>) -> AssocArrayItem {
    {
        let class_version = cursor.i32(90);
        let location = [cursor.i32(90), cursor.i32(90), cursor.i32(90)];
        let flags = cursor.i32(90);
        let uses_default_transform = cursor
            .entries
            .get(cursor.position)
            .map(|entry| entry.0 == 11)
            .unwrap_or(false);
        let mut x_direction = Vector3::ZERO;
        let mut transform = [0.0; 16];
        if uses_default_transform {
            x_direction.x = cursor.f64(11);
            x_direction.y = cursor.f64(21);
            x_direction.z = cursor.f64(31);
        } else {
            for value in &mut transform {
                *value = cursor.f64(40);
            }
        }
        let relative_transform = (flags & 2 != 0).then(|| {
            let mut matrix = [0.0; 16];
            for value in &mut matrix {
                *value = cursor.f64(40);
            }
            matrix
        });
        let consecutive_handles = cursor.entries[cursor.position..]
            .iter()
            .take_while(|entry| entry.0 == 330)
            .count();
        let first_handle =
            (consecutive_handles > usize::from(flags & 0x10 != 0)).then(|| cursor.handle(330));
        let second_handle = (flags & 0x10 != 0).then(|| cursor.handle(330));
        AssocArrayItem {
            class_version,
            location,
            flags,
            uses_default_transform,
            x_direction,
            transform,
            relative_transform,
            first_handle,
            second_handle,
        }
    }
}

fn read_dimension_association_dxf(record: &AssocDxfRecord) -> AssocDimensionAssociation {
    // ACAD writes the dimension handle before the scalar DIMASSOC fields,
    // while dwg2.spec lists it after them. Read it independently so both
    // orderings decode without advancing the positional reference cursor.
    let dimension = record.handle("AcDbDimAssoc", 330, 0);
    let mut cursor = AssocCursor::new(record, "AcDbDimAssoc");
    let associativity = cursor.i32(90);
    let trans_space = cursor.bool(70);
    let rotated_type = cursor.i32(71) as u8;
    let mut references: [Vec<AssocDimensionReference>; 4] = std::array::from_fn(|_| Vec::new());
    let mut total_references = 0usize;
    'slots: for slot in 0..4 {
        if associativity & (1 << slot) == 0 {
            continue;
        }
        loop {
            if total_references >= 6 || cursor.peek_code() != Some(1) {
                break 'slots;
            }
            let class_name = cursor.text(1);
            let osnap_type = cursor.i32(72) as u8;
            let xrefs = cursor.consecutive_handles(331);
            let (main_subent_type, main_gs_marker, xref_paths) =
                if AssocDimensionReference::stores_main_subentity(osnap_type, xrefs.len()) {
                    (cursor.i32(73), cursor.i32(91), cursor.consecutive_text(301))
                } else {
                    (0, 0, Vec::new())
                };
            let osnap_distance = cursor.f64(40);
            let osnap_point = Vector3::new(cursor.f64(10), cursor.f64(20), cursor.f64(30));
            let (
                intersection_objects,
                intersection_subent_type,
                intersection_gs_marker,
                intersection_xref_paths,
            ) = if osnap_type == 6 || osnap_type == 11 {
                (
                    cursor.consecutive_handles(332),
                    cursor.i32(74),
                    cursor.i32(92),
                    cursor.consecutive_text(302),
                )
            } else {
                (Vec::new(), 0, 0, Vec::new())
            };
            let has_last_point_reference = cursor.bool(75);
            references[slot].push(AssocDimensionReference {
                class_name,
                osnap_type,
                xrefs,
                main_subent_type,
                main_gs_marker,
                xref_paths,
                osnap_distance,
                osnap_point,
                intersection_objects,
                intersection_subent_type,
                intersection_gs_marker,
                intersection_xref_paths,
                has_last_point_reference,
            });
            total_references += 1;
            if !has_last_point_reference {
                break;
            }
        }
    }
    AssocDimensionAssociation {
        associativity,
        trans_space,
        rotated_type,
        dimension,
        references,
    }
}

fn read_static_pers_subent_manager_dxf(record: &AssocDxfRecord) -> PersSubentManager {
    let mut cursor = AssocCursor::new(record, "AcDbPersSubentManager");
    let class_version = cursor.i32(90);
    let marker_zero = cursor.i32(90);
    let marker_two = cursor.i32(90);
    let associative_step_count = cursor.i32(90);
    let associative_subent_count = cursor.i32(90);
    let mut values = Vec::new();
    while cursor.peek_code() == Some(90) {
        values.push(cursor.i32(90));
    }
    PersSubentManager {
        class_version,
        marker_zero,
        marker_two,
        associative_step_count,
        associative_subent_count,
        values,
    }
}

impl SectionReader<'_> {
    pub(super) fn read_associative_object_dxf(
        &mut self,
        dxf_name: &str,
        dxf_version: crate::types::DxfVersion,
        notifications: &mut crate::notification::NotificationCollection,
    ) -> Result<AssociativeObject> {
        let mut record = AssocDxfRecord::default();
        let mut section = String::new();
        let mut group = String::new();
        let mut owner_seen = false;
        while let Some(pair) = self.reader.read_pair()? {
            if pair.code == 0 {
                self.reader.push_back(pair);
                break;
            }
            match pair.code {
                5 => record.handle = parse_dxf_handle(&pair.value_string),
                102 => group = pair.value_string.clone(),
                330 if group == "{ACAD_REACTORS" => {
                    record.reactors.push(parse_dxf_handle(&pair.value_string));
                }
                360 if group == "{ACAD_XDICTIONARY" => {
                    record.xdictionary_handle = Some(parse_dxf_handle(&pair.value_string));
                }
                330 if !owner_seen && group.is_empty() && section.is_empty() => {
                    record.owner = parse_dxf_handle(&pair.value_string);
                    owner_seen = true;
                }
                100 => section = pair.value_string.clone(),
                _ => record
                    .sections
                    .entry(section.clone())
                    .or_default()
                    .push((pair.code, pair.value_string)),
            }
            if group == "}" {
                group.clear();
            }
        }
        let canonical = associative_canonical_name(dxf_name);
        let data = match canonical.as_str() {
            "ASSOCDEPENDENCY" => AssociativeData::Dependency(read_dependency(&record)),
            "ASSOCVALUEDEPENDENCY" => {
                let mut cursor = AssocCursor::new(&record, "AcDbAssocValueDependency");
                AssociativeData::ValueDependency(Box::new(AssocValueDependency {
                    dependency: read_dependency(&record),
                    class_version: cursor.i32(90),
                    name: cursor.text(1),
                    value: read_eval(&mut cursor, None),
                }))
            }
            "ASSOCGEOMDEPENDENCY" => {
                // 90 version, 290 enabled, then the subentity id: 1 class
                // name, 90 fields, 290 compound-object bit. Older output of
                // this crate put the id under an AcDbAssocPersSubentId marker.
                let section = if record.sections.contains_key("AcDbAssocPersSubentId") {
                    "AcDbAssocPersSubentId"
                } else {
                    "AcDbAssocGeomDependency"
                };
                let entries = record
                    .sections
                    .get(section)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                let start = entries.iter().position(|(code, _)| *code == 1);
                let class_name = start
                    .map(|index| entries[index].1.clone())
                    .unwrap_or_default();
                let tail = start.map(|index| &entries[index + 1..]).unwrap_or_default();
                let values = tail
                    .iter()
                    .take_while(|(code, _)| *code == 90)
                    .map(|(_, value)| value.trim().parse().unwrap_or(0))
                    .collect();
                let dependent_on_compound_object = tail
                    .iter()
                    .find(|(code, _)| *code == 290)
                    .is_some_and(|(_, value)| value.trim() != "0");
                AssociativeData::GeomDependency(Box::new(AssocGeomDependency {
                    dependency: read_dependency(&record),
                    class_version: record.i16("AcDbAssocGeomDependency", 90, 0),
                    enabled: record.bool("AcDbAssocGeomDependency", 290, 0),
                    persistent_subent: AssocPersistentSubentId {
                        class_code: AssocPersistentSubentId::code_for_class_name(&class_name)
                            .unwrap_or(0),
                        class_name,
                        dependent_on_compound_object,
                        values,
                        leading_flag: false,
                    },
                }))
            }
            "ASSOCACTION" => AssociativeData::Action(read_action(&record)),
            "ASSOCNETWORK" => {
                let mut cursor = AssocCursor::new(&record, "AcDbAssocNetwork");
                let network_version = cursor.i16(90);
                let network_action_index = cursor.i32(90);
                let count = cursor.i32(90).max(0).min(100_000);
                let mut actions = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let mut dependency = Handle::NULL;
                    let mut is_owned = false;
                    while let Some((code, value)) = cursor.entries.get(cursor.position) {
                        cursor.position += 1;
                        if *code == 330 || *code == 360 {
                            dependency = parse_dxf_handle(value);
                            is_owned = *code == 360;
                            break;
                        }
                    }
                    actions.push(AssocActionDependency {
                        is_owned,
                        dependency,
                    });
                }
                let count = cursor.i32(90).max(0).min(100_000);
                let mut owned_actions = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    owned_actions.push(cursor.handle(330));
                }
                AssociativeData::Network(Box::new(AssocNetwork {
                    action: read_action(&record),
                    network_version,
                    network_action_index,
                    actions,
                    owned_actions,
                }))
            }
            name if surface_kind(name).is_some() => AssociativeData::SurfaceActionBody(
                Box::new(read_surface(&record, surface_kind(name).unwrap())),
            ),
            "ASSOCRESTOREENTITYSTATEACTIONBODY" => {
                AssociativeData::AnnotationActionBody(Box::new(AssocAnnotationActionBody {
                    kind: AssocAnnotationKind::RestoreEntityState,
                    action_body: AssocActionBody {
                        version: record.i32("AcDbAssocActionBody", 90, 0),
                    },
                    class_version: record.i32("AcDbAssocRestoreEntityStateActionBody", 90, 0),
                    entity: record.handle("AcDbAssocRestoreEntityStateActionBody", 330, 0),
                    ..AssocAnnotationActionBody::default()
                }))
            }
            "ASSOCMLEADERACTIONBODY" => {
                let count = record
                    .i32("AcDbAssocMLeaderActionBody", 90, 1)
                    .max(0)
                    .min(100_000);
                let ids = record.values("AcDbAssocMLeaderActionBody", 90);
                let handles = record.values("AcDbAssocMLeaderActionBody", 330);
                let mut actions = Vec::with_capacity(count as usize);
                for index in 0..count as usize {
                    actions.push(AssocAnnotationDependency {
                        dependency_id: ids
                            .get(index + 2)
                            .and_then(|value| value.parse().ok())
                            .unwrap_or_default(),
                        dependency: handles
                            .get(index)
                            .map(|value| parse_dxf_handle(value))
                            .unwrap_or(Handle::NULL),
                    });
                }
                AssociativeData::AnnotationActionBody(Box::new(AssocAnnotationActionBody {
                    kind: AssocAnnotationKind::MLeader,
                    annotation: read_annotation_base(&record),
                    class_version: record.i32("AcDbAssocMLeaderActionBody", 90, 0),
                    actions,
                    ..AssocAnnotationActionBody::default()
                }))
            }
            "ASSOCALIGNEDDIMACTIONBODY"
            | "ASSOC3POINTANGULARDIMACTIONBODY"
            | "ASSOCORDINATEDIMACTIONBODY"
            | "ASSOCROTATEDDIMACTIONBODY" => {
                let (kind, section) = match canonical.as_str() {
                    "ASSOCALIGNEDDIMACTIONBODY" => (
                        AssocAnnotationKind::AlignedDimension,
                        "ACDBASSOCALIGNEDDIMACTIONBODY",
                    ),
                    "ASSOC3POINTANGULARDIMACTIONBODY" => (
                        AssocAnnotationKind::ThreePointAngularDimension,
                        "Assoc3PointAngularDimActionBody",
                    ),
                    "ASSOCORDINATEDIMACTIONBODY" => (
                        AssocAnnotationKind::OrdinateDimension,
                        "AssocOrdinatedDimActionBody",
                    ),
                    _ => (
                        AssocAnnotationKind::RotatedDimension,
                        "AssocRotatedDimActionBody",
                    ),
                };
                AssociativeData::AnnotationActionBody(Box::new(AssocAnnotationActionBody {
                    kind,
                    annotation: read_annotation_base(&record),
                    class_version: record.i32(section, 90, 0),
                    read_node: record.handle(section, 330, 0),
                    dimension_node: record.handle(section, 330, 1),
                    dependency: record.handle(section, 330, 2),
                    ..AssocAnnotationActionBody::default()
                }))
            }
            "ASSOCPERSSUBENTMANAGER" => {
                let mut cursor = AssocCursor::new(&record, "AcDbAssocPersSubentManager");
                let class_version = cursor.i32(90);
                let markers = [cursor.i32(90), cursor.i32(90), cursor.i32(90)];
                let last_id = cursor.i32(90);
                let step_count = cursor.count(90);
                let steps = (0..step_count)
                    .map(|_| AssocPersSubentStep {
                        kind: cursor.i32(90),
                        status: cursor.i32(90),
                        ids: cursor.i32_list(90),
                        integers: cursor.i32_list(90),
                        reals: (0..cursor.count(90)).map(|_| cursor.f64(40)).collect(),
                    })
                    .collect();
                let mut values = Vec::new();
                while cursor.peek_code() == Some(90) {
                    values.push(cursor.i32(90));
                }
                AssociativeData::PersSubentManager(AssocPersSubentManager {
                    class_version,
                    markers,
                    last_id,
                    steps,
                    values,
                    final_flag: record.bool("AcDbAssocPersSubentManager", 290, 0),
                })
            }
            "ASSOCEDGEACTIONPARAM" => {
                let single = AssocSingleDependencyActionParam {
                    action_param: read_action_param(&record),
                    dependency_class_version: record.i32(
                        "AcDbAssocSingleDependencyActionParam",
                        90,
                        0,
                    ),
                    dependency: record.handle("AcDbAssocSingleDependencyActionParam", 330, 0),
                    class_version: record.i32("AcDbAssocEdgeActionParam", 90, 0),
                };
                let action_type = record.i32("AcDbAssocEdgeActionParam", 90, 1);
                AssociativeData::EdgeActionParam(AssocEdgeActionParam {
                    single_dependency: single,
                    parameter: record.handle("AcDbAssocEdgeActionParam", 330, 0),
                    has_action: record.bool("AcDbAssocEdgeActionParam", 290, 0),
                    action_type,
                    subcurve_kind: match action_type {
                        11 => AssocSubcurveKind::Arc,
                        17 => AssocSubcurveKind::Ellipse,
                        19 => AssocSubcurveKind::Line,
                        23 => AssocSubcurveKind::LineSegment3d,
                        42 => AssocSubcurveKind::Nurb3d,
                        27 => AssocSubcurveKind::Curve3d,
                        _ => AssocSubcurveKind::None,
                    },
                    curve: read_edge_curve(&record),
                })
            }
            "ASSOC2DCONSTRAINTGROUP" => {
                let has_group_section = record.sections.contains_key("AcDbAssoc2dConstraintGroup");
                let section = if has_group_section {
                    "AcDbAssoc2dConstraintGroup"
                } else {
                    "AcDbAssocAction"
                };
                let mut cursor = AssocCursor::new(&record, section);
                if !has_group_section {
                    skip_action(&mut cursor);
                }
                let version = cursor.i32(90);
                let flag = cursor.bool(70);
                let mut work_plane = [Vector3::ZERO; 3];
                for point in &mut work_plane {
                    point.x = cursor.f64(10);
                    point.y = cursor.f64(20);
                    point.z = cursor.f64(30);
                }
                let dependency = cursor.handle(360);
                let count = cursor.i32(90).max(0).min(100_000);
                let mut actions = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    actions.push(cursor.handle(360));
                }
                let next_node_id = cursor.i32(90);
                let mut nodes = Vec::new();
                // Native R2010 stores a count followed by class/owner/node
                // records. Earlier codec output used the later registry
                // layout even for R2010, so distinguish their actual fields.
                let inline_nodes = dxf_version < crate::types::DxfVersion::AC1027
                    && cursor.peek_code() == Some(90)
                    && cursor
                        .entries
                        .get(cursor.position + 1)
                        .map_or(true, |entry| entry.0 == 1);
                if inline_nodes {
                    let count = cursor.i32(90).max(0).min(100_000);
                    if count > 0 {
                        nodes.push(AssocConstraintNode::default());
                    }
                    for _ in 0..count {
                        let class_name = cursor.text(1);
                        if cursor.peek_code() == Some(330) {
                            let _group_owner = cursor.handle(330);
                        }
                        // Bound each inline node by its next class marker so
                        // an absent optional field cannot consume later nodes.
                        let end = cursor.entries[cursor.position..]
                            .iter()
                            .position(|entry| entry.0 == 1)
                            .map(|offset| cursor.position + offset)
                            .unwrap_or(cursor.entries.len());
                        let mut node_cursor = AssocCursor {
                            entries: &cursor.entries[cursor.position..end],
                            position: 0,
                            ambiguous_value_params: cursor.ambiguous_value_params,
                        };
                        let mut node = read_constraint_common(&mut node_cursor, dxf_version);
                        node.data = read_constraint_data(&mut node_cursor, &class_name, false);
                        if matches!(node.data, AssocConstraintNodeData::None) {
                            return Err(crate::error::DxfError::NotImplemented(format!(
                                "Unsupported DXF constraint node class {class_name}"
                            )));
                        }
                        node.class_name = class_name;
                        nodes.push(node);
                        cursor.position = end;
                    }
                } else if next_node_id > 0 {
                    nodes.push(read_constraint_root(&mut cursor));
                    let after_root = cursor.position;
                    let registered_count = cursor.i32(90).max(0).min(100_000);
                    let has_registry = registered_count == 0 || cursor.peek_code() == Some(1);
                    if has_registry {
                        let mut registry = Vec::with_capacity(registered_count as usize);
                        for _ in 0..registered_count {
                            registry.push((cursor.text(1), cursor.i32(90)));
                        }
                        for (class_name, registry_node_id) in registry {
                            let mut node = read_constraint_common(&mut cursor, dxf_version);
                            if node.node_id == 0 {
                                node.node_id = registry_node_id;
                            }
                            node.class_name = class_name;
                            node.data = read_constraint_data(&mut cursor, &node.class_name, true);
                            if matches!(node.data, AssocConstraintNodeData::None) {
                                return Err(crate::error::DxfError::NotImplemented(format!(
                                    "Unsupported DXF constraint node class {}",
                                    node.class_name
                                )));
                            }
                            nodes.push(node);
                        }
                    } else {
                        cursor.position = after_root;
                        for _ in 1..next_node_id.max(0).min(100_000) {
                            nodes.push(read_constraint_common(&mut cursor, dxf_version));
                        }
                    }
                }
                AssociativeData::ConstraintGroup(Box::new(Assoc2dConstraintGroup {
                    action: read_action(&record),
                    version,
                    flag,
                    work_plane,
                    dependency,
                    actions,
                    next_node_id,
                    nodes,
                }))
            }
            "ASSOCVARIABLE" => {
                let mut cursor = AssocCursor::new(&record, "AcDbAssocVariable");
                let action = read_action(&record);
                let class_version = cursor.i32(90);
                let name = cursor.text(1);
                let expression = cursor.text(1);
                let evaluator = cursor.text(1);
                let description = cursor.text(1);
                // An eval variant has no 290 form, so a 290 here is the
                // cached-value flag and the value was empty.
                let value = if cursor.peek_code() == Some(290) {
                    AssocEvalVariant::default()
                } else {
                    read_eval(&mut cursor, None)
                };
                let has_cached_value = cursor.bool(290);
                let cached_value = if has_cached_value {
                    cursor.text(1)
                } else {
                    String::new()
                };
                let flag = cursor.bool(290);
                // Each dependency is a 360 and a 90 group, so the groups
                // left bound how many can follow.
                let count = (cursor.i32(90).max(0) as usize)
                    .min(cursor.remaining() / 2)
                    .min(100_000);
                let dependencies = (0..count)
                    .map(|_| AssocVariableDependency {
                        dependency: cursor.handle(360),
                        flags: cursor.i32(90),
                    })
                    .collect();
                AssociativeData::Variable(Box::new(AssocVariable {
                    action,
                    class_version,
                    name,
                    expression,
                    evaluator,
                    description,
                    value,
                    has_cached_value,
                    cached_value,
                    flag,
                    dependencies,
                }))
            }
            "ASSOCACTIONPARAM" => AssociativeData::ActionParam(read_action_param(&record)),
            "ASSOCCOMPOUNDACTIONPARAM" => {
                AssociativeData::CompoundActionParam(read_compound(&record))
            }
            "ASSOCOSNAPPOINTREFACTIONPARAM" => {
                let section = "ACDBASSOCOSNAPPOINTREFACTIONPARAM";
                AssociativeData::OsnapPointRefActionParam(AssocOsnapPointRefActionParam {
                    compound: read_compound(&record),
                    status: record.i16(section, 90, 0),
                    osnap_mode: record.byte(section, 90, 1),
                    parameter: record.f64(section, 40, 0),
                })
            }
            "ASSOCPOINTREFACTIONPARAM" => {
                AssociativeData::PointRefActionParam(read_compound(&record))
            }
            "ASSOCOBJECTACTIONPARAM"
            | "ASSOCFACEACTIONPARAM"
            | "ASSOCVERTEXACTIONPARAM"
            | "ASSOCASMBODYACTIONPARAM"
            | "ASSOCTRIMMINGBODYACTIONPARAM" => {
                let (section, class_code) = match canonical.as_str() {
                    // the class version of the body parameter it derives from
                    "ASSOCFACEACTIONPARAM" => ("AcDbAssocAsmBodyActionParam", 90),
                    "ASSOCVERTEXACTIONPARAM" => ("AcDbAssocVertexActionParam", 90),
                    "ASSOCASMBODYACTIONPARAM" | "ASSOCTRIMMINGBODYACTIONPARAM" => {
                        ("AcDbAssocAsmBodyActionParam", 90)
                    }
                    _ => ("AcDbAssocObjectActionParam", 90),
                };
                let single = AssocSingleDependencyActionParam {
                    action_param: read_action_param(&record),
                    dependency_class_version: record.i32(
                        "AcDbAssocSingleDependencyActionParam",
                        90,
                        0,
                    ),
                    dependency: record.handle("AcDbAssocSingleDependencyActionParam", 330, 0),
                    class_version: record.i32(section, class_code, 0),
                };
                match canonical.as_str() {
                    "ASSOCFACEACTIONPARAM" => {
                        AssociativeData::FaceActionParam(AssocFaceActionParam {
                            single_dependency: single,
                            class_version: record.i32("AcDbAssocFaceActionParam", 90, 0),
                            index: record.i32("AcDbAssocFaceActionParam", 90, 1),
                        })
                    }
                    "ASSOCVERTEXACTIONPARAM" => {
                        AssociativeData::VertexActionParam(AssocVertexActionParam {
                            single_dependency: single,
                            point: record.point(section, 10, 0),
                        })
                    }
                    "ASSOCASMBODYACTIONPARAM" => AssociativeData::AsmBodyActionParam(Box::new(
                        read_asm_body(&record, single),
                    )),
                    "ASSOCTRIMMINGBODYACTIONPARAM" => {
                        let face = "AcDbAssocFaceActionParam";
                        let section = "AcDbAssocTrimmingBodyActionParam";
                        AssociativeData::TrimmingBodyActionParam(Box::new(
                            AssocTrimmingBodyActionParam {
                                body: read_asm_body(&record, single),
                                face_class_version: record.i32(face, 90, 0),
                                index: record.i32(face, 90, 1),
                                class_version: record.i32(section, 90, 0),
                                option: record.i32(section, 280, 0) as u8,
                            },
                        ))
                    }
                    _ => AssociativeData::ObjectActionParam(single),
                }
            }
            "ASSOCPATHACTIONPARAM" => AssociativeData::PathActionParam(AssocPathActionParam {
                compound: read_compound(&record),
                version: record.i32("AcDbAssocPathActionParam", 90, 0),
            }),
            "ASSOCTRIMMINGPATHACTIONPARAM" => {
                let section = "AcDbAssocTrimmingPathActionParam";
                AssociativeData::TrimmingPathActionParam(AssocTrimmingPathActionParam {
                    path: AssocPathActionParam {
                        compound: read_compound(&record),
                        version: record.i32("AcDbAssocPathActionParam", 90, 0),
                    },
                    class_version: record.i32(section, 90, 0),
                    direction: record.point(section, 10, 0),
                    option: record.i32(section, 90, 1) as u8,
                })
            }
            "ASSOCIMPLIEDSURFACEORSOLIACTIONBODY" => {
                AssociativeData::ImpliedSurfaceActionBody(AssocImpliedSurfaceActionBody {
                    action_body: AssocActionBody {
                        version: record.i32("AcDbAssocActionBody", 90, 0),
                    },
                    class_version: record.i32("AcDbAssocImpliedSurfaceOrSolidActionBody", 90, 0),
                })
            }
            "ASSOCDIMDEPENDENCYBODY" => {
                AssociativeData::DimDependencyBody(AssocDimDependencyBody {
                    dependency_body_version: record.i16("AcDbAssocDependencyBody", 90, 0),
                    base_version: record.i16("AcDbImpAssocDimDependencyBodyBase", 90, 0),
                    name: record.text("AcDbImpAssocDimDependencyBodyBase", 1, 0),
                    class_version: record.i16("AcDbAssocDimDependencyBody", 90, 0),
                })
            }
            "ASSOCARRAYMODIFYPARAMETERS"
            | "ASSOCARRAYPATHPARAMETERS"
            | "ASSOCARRAYPOLARPARAMETERS"
            | "ASSOCARRAYRECTANGULARPARAMETERS" => {
                AssociativeData::ArrayParameters(read_array_parameters(&record))
            }
            "ASSOCARRAYACTIONBODY" | "ASSOCARRAYMODIFYACTIONBODY" => {
                // 90 version, 1 parameters class, 90 item list version,
                // 90 count, 1 item class; each item under its own
                // AcDbAssocArrayItem marker; the body matrix (40 x16) ends
                // the record (after the last item).
                let mut cursor = AssocCursor::new(&record, "AcDbAssocArrayActionBody");
                let version = cursor.i32(90);
                let parameter_block = cursor.text(1);
                let has_items = cursor.peek_code() == Some(90);
                let item_list_version = if has_items { cursor.i32(90) } else { 0 };
                let count = if has_items {
                    cursor.i32(90).max(0).min(100_000)
                } else {
                    0
                };
                let item_class = if has_items {
                    cursor.text(1)
                } else {
                    String::new()
                };
                let mut item_cursor = AssocCursor::new(&record, "AcDbAssocArrayItem");
                let items: Vec<_> = (0..count)
                    .map(|_| read_array_item(&mut item_cursor))
                    .collect();
                let matrix_cursor = if count > 0 {
                    &mut item_cursor
                } else {
                    &mut cursor
                };
                let mut matrix = [0.0; 16];
                for target in &mut matrix {
                    *target = matrix_cursor.f64(40);
                }
                let body = AssocArrayActionBody {
                    action_body: AssocActionBody {
                        version: record.i32("AcDbAssocActionBody", 90, 0),
                    },
                    parameter_body: read_parameter_body(&record, false),
                    version,
                    parameter_block,
                    item_list_version,
                    item_class,
                    items,
                    transform: matrix,
                };
                if canonical == "ASSOCARRAYMODIFYACTIONBODY" {
                    let mut cursor = AssocCursor::new(&record, "AcDbAssocArrayModifyActionBody");
                    // Versions of this crate wrote the status under code 70.
                    let status = match cursor.entries.first() {
                        Some((70, _)) => cursor.i16(70),
                        _ => cursor.i16(90),
                    };
                    let count = cursor.i32(90).max(0).min(100_000);
                    let mut item_locations = Vec::with_capacity(count as usize);
                    for _ in 0..count {
                        item_locations.push([cursor.i32(90), cursor.i32(90), cursor.i32(90)]);
                    }
                    AssociativeData::ArrayModifyActionBody(Box::new(AssocArrayModifyActionBody {
                        body,
                        status,
                        item_locations,
                    }))
                } else {
                    AssociativeData::ArrayActionBody(Box::new(body))
                }
            }
            "ACDBCENTERMARKACTIONBODY" | "ACDBCENTERLINEACTIONBODY" => {
                AssociativeData::SmartCenterActionBody(AssocSmartCenterActionBody {
                    action_body: AssocActionBody {
                        version: record.i32("AcDbAssocActionBody", 90, 0),
                    },
                    parameter_body: read_parameter_body(&record, false),
                    version: record.i32("AcDbSmartCenterActionBody", 90, 0),
                })
            }
            "ASSOCVIEWREPACTIONBODY" => {
                let section = "AcDbAssocViewRepActionBody";
                AssociativeData::ViewRepActionBody(AssocViewRepActionBody {
                    action_body: AssocActionBody {
                        version: record.i32("AcDbAssocActionBody", 90, 0),
                    },
                    class_version: record.i16(section, 70, 0),
                    view_rep: record.handle(section, 360, 0),
                    view_type: record.i32(section, 90, 0),
                    rotation: record.f64(section, 40, 0),
                })
            }
            "ASSOCVIEWBORDERACTIONPARAM"
            | "ASSOCVIEWREPACTIONPARAM"
            | "ASSOCVIEWSYMBOLACTIONPARAM"
            | "ASSOCVIEWSTYLEACTIONPARAM" => {
                let (kind, section) = match canonical.as_str() {
                    "ASSOCVIEWREPACTIONPARAM" => (
                        AssocViewObjectActionParamKind::ViewRep,
                        "AcDbAssocViewRepActionParam",
                    ),
                    "ASSOCVIEWSYMBOLACTIONPARAM" => (
                        AssocViewObjectActionParamKind::ViewSymbol,
                        "AcDbAssocViewSymbolActionParam",
                    ),
                    "ASSOCVIEWSTYLEACTIONPARAM" => (
                        AssocViewObjectActionParamKind::ViewStyle,
                        "AcDbAssocViewStyleActionParam",
                    ),
                    _ => (
                        AssocViewObjectActionParamKind::ViewBorder,
                        "AcDbAssocViewBorderActionParam",
                    ),
                };
                AssociativeData::ViewObjectActionParam(AssocViewObjectActionParam {
                    kind,
                    single_dependency: AssocSingleDependencyActionParam {
                        action_param: read_action_param(&record),
                        dependency_class_version: record.i32(
                            "AcDbAssocSingleDependencyActionParam",
                            90,
                            0,
                        ),
                        dependency: record.handle("AcDbAssocSingleDependencyActionParam", 330, 0),
                        class_version: record.i32("AcDbAssocObjectActionParam", 90, 0),
                    },
                    class_version: record.i16(section, 70, 0),
                })
            }
            "ASSOCVIEWREPHATCHMANAGER" => {
                let mut cursor = AssocCursor::new(&record, "AcDbAssocViewRepHatchManager");
                let class_version = cursor.i16(70);
                let count = cursor.i32(90).max(0).min(100_000);
                let mut items = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    items.push(AssocViewRepHatchManagerItem {
                        first_id: cursor.i64(160),
                        second_id: cursor.i64(160),
                        status: cursor.i32(90),
                        parameter: cursor.handle(330),
                    });
                }
                AssociativeData::ViewRepHatchManager(Box::new(AssocViewRepHatchManager {
                    compound: read_compound(&record),
                    class_version,
                    items,
                }))
            }
            "ASSOCVIEWREPHATCHACTIONPARAM" => {
                let section = "AcDbAssocViewRepHatchActionParam";
                AssociativeData::ViewRepHatchActionParam(AssocViewRepHatchActionParam {
                    single_dependency: AssocSingleDependencyActionParam {
                        action_param: read_action_param(&record),
                        dependency_class_version: record.i32(
                            "AcDbAssocSingleDependencyActionParam",
                            90,
                            0,
                        ),
                        dependency: record.handle("AcDbAssocSingleDependencyActionParam", 330, 0),
                        class_version: record.i32("AcDbAssocObjectActionParam", 90, 0),
                    },
                    class_version: record.i16(section, 70, 0),
                    normal: record.point(section, 210, 0),
                    hatch_index: record.i32(section, 90, 0),
                    flags: record.i32(section, 90, 1),
                })
            }
            "ASSOCVIEWLABELACTIONPARAM" => {
                let section = "AcDbAssocViewLabelActionParam";
                AssociativeData::ViewLabelActionParam(AssocViewLabelActionParam {
                    single_dependency: AssocSingleDependencyActionParam {
                        action_param: read_action_param(&record),
                        dependency_class_version: record.i32(
                            "AcDbAssocSingleDependencyActionParam",
                            90,
                            0,
                        ),
                        dependency: record.handle("AcDbAssocSingleDependencyActionParam", 330, 0),
                        class_version: record.i32("AcDbAssocObjectActionParam", 90, 0),
                    },
                    class_version: record.i16(section, 70, 0),
                    label_version: record.i16(section, 70, 1),
                    offset: Vector2::new(record.f64(section, 210, 0), record.f64(section, 220, 0)),
                    flag: record.byte(section, 280, 0),
                })
            }
            "DIMASSOC" => {
                AssociativeData::DimensionAssociation(read_dimension_association_dxf(&record))
            }
            "PERSUBENTMGR" => AssociativeData::PersSubentManagerStatic(
                read_static_pers_subent_manager_dxf(&record),
            ),
            _ => AssociativeData::Unknown,
        };
        let ambiguous = record.ambiguous_value_params.get();
        if ambiguous > 0 {
            notifications.notify(
                crate::notification::NotificationType::Warning,
                format!(
                    "{dxf_name} {}: {ambiguous} value parameter(s) mix empty values with \
                     handle values that DXF does not tell apart; handle values were \
                     assigned to the earliest variables",
                    record.handle
                ),
            );
        }
        Ok(AssociativeObject {
            handle: record.handle,
            owner: record.owner,
            reactors: record.reactors,
            xdictionary_handle: record.xdictionary_handle,
            dxf_name: dxf_name.to_string(),
            cpp_class_name: associative_cpp_class_name(dxf_name)
                .unwrap_or("AcDbObject")
                .to_string(),
            data,
            source_version: None,
        })
    }
}
