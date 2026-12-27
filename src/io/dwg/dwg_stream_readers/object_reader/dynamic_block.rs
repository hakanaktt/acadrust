use crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
use crate::io::dwg::dwg_version::DwgVersion;
use crate::objects::*;
use crate::types::DxfVersion;
use crate::types::Handle;

use super::safe_count;

fn read_eval_value(reader: &mut DwgMergedReader, code: i16) -> BlockEvalValue {
    match code {
        40 => BlockEvalValue::Real(reader.read_bit_double()),
        10 | 11 => {
            let point = reader.read_2raw_double();
            BlockEvalValue::Point([point.x, point.y])
        }
        1 => BlockEvalValue::Text(reader.read_variable_text()),
        90 => BlockEvalValue::Long(reader.read_bit_long()),
        91 => BlockEvalValue::Handle(Handle::from(reader.read_handle())),
        70 => BlockEvalValue::Short(reader.read_bit_short()),
        _ => BlockEvalValue::None,
    }
}

fn read_eval(reader: &mut DwgMergedReader) -> BlockEvalExpression {
    let parent_id = reader.read_bit_long();
    let major = reader.read_bit_long();
    let minor = reader.read_bit_long();
    let value_code = reader.read_bit_short();
    let value = read_eval_value(reader, value_code);
    let node_id = reader.read_bit_long();
    BlockEvalExpression {
        parent_id,
        major,
        minor,
        value_code,
        value,
        node_id,
    }
}

fn read_element(reader: &mut DwgMergedReader) -> BlockElement {
    BlockElement {
        eval: read_eval(reader),
        name: reader.read_variable_text(),
        major: reader.read_bit_long(),
        minor: reader.read_bit_long(),
        eed_1071: reader.read_bit_long(),
    }
}

fn read_connection(reader: &mut DwgMergedReader) -> BlockConnection {
    BlockConnection {
        code: reader.read_bit_long(),
        name: reader.read_variable_text(),
    }
}

fn read_property(reader: &mut DwgMergedReader) -> BlockParameterProperty {
    let count = safe_count(reader.read_bit_long(), reader);
    let mut connections = Vec::with_capacity(count as usize);
    for _ in 0..count {
        connections.push(read_connection(reader));
    }
    BlockParameterProperty { connections }
}

fn read_parameter(reader: &mut DwgMergedReader) -> BlockParameter {
    BlockParameter {
        element: read_element(reader),
        show_properties: reader.read_bit(),
        chain_actions: reader.read_bit(),
    }
}

fn read_one_point(reader: &mut DwgMergedReader) -> BlockOnePointParameter {
    let parameter = read_parameter(reader);
    let definition_point = reader.read_3bit_double();
    let properties = [read_property(reader), read_property(reader)];
    let property_count = reader.read_bit_long();
    BlockOnePointParameter {
        parameter,
        definition_point,
        properties,
        property_count,
    }
}

fn read_two_point(reader: &mut DwgMergedReader) -> BlockTwoPointParameter {
    let parameter = read_parameter(reader);
    let definition_base_point = reader.read_3bit_double();
    let definition_end_point = reader.read_3bit_double();
    let properties = [
        read_property(reader),
        read_property(reader),
        read_property(reader),
        read_property(reader),
    ];
    let mut property_states = [0; 4];
    for state in &mut property_states {
        *state = reader.read_bit_long();
    }
    BlockTwoPointParameter {
        parameter,
        definition_base_point,
        definition_end_point,
        properties,
        property_states,
        parameter_base_location: reader.read_bit_short(),
        updated_base_point: None,
        base_point: None,
        updated_end_point: None,
        end_point: None,
    }
}

fn read_grip(reader: &mut DwgMergedReader) -> BlockGrip {
    BlockGrip {
        element: read_element(reader),
        flags_91: reader.read_bit_long(),
        flags_92: reader.read_bit_long(),
        location: reader.read_3bit_double(),
        insert_cycling: reader.read_bit(),
        insert_cycling_weight: reader.read_bit_long(),
    }
}

fn read_action(reader: &mut DwgMergedReader) -> BlockAction {
    let element = read_element(reader);
    let display_location = reader.read_3bit_double();
    let dependency_count = safe_count(reader.read_bit_long(), reader);
    let mut dependencies = Vec::with_capacity(dependency_count as usize);
    for _ in 0..dependency_count {
        dependencies.push(Handle::from(reader.read_handle()));
    }
    let parameter_count = safe_count(reader.read_bit_long(), reader);
    let mut action_ids = Vec::with_capacity(parameter_count as usize);
    for _ in 0..parameter_count {
        action_ids.push(reader.read_bit_long());
    }
    BlockAction {
        element,
        display_location,
        dependencies,
        action_ids,
    }
}

fn read_action_with_base(reader: &mut DwgMergedReader) -> BlockActionWithBasePoint {
    BlockActionWithBasePoint {
        action: read_action(reader),
        offset: reader.read_3bit_double(),
        connections: vec![read_connection(reader), read_connection(reader)],
        dependent: reader.read_bit(),
        base_point: reader.read_3bit_double(),
    }
}

fn read_value_set(reader: &mut DwgMergedReader) -> BlockParameterValueSet {
    let flags = reader.read_bit_long();
    let minimum = reader.read_bit_double();
    let maximum = reader.read_bit_double();
    let increment = reader.read_bit_double();
    let count = safe_count(reader.read_bit_short() as i32, reader);
    let mut values = Vec::with_capacity(count as usize);
    for _ in 0..count {
        values.push(reader.read_bit_double());
    }
    BlockParameterValueSet {
        description: String::new(),
        flags,
        minimum,
        maximum,
        increment,
        values,
    }
}

fn read_constraint(reader: &mut DwgMergedReader) -> BlockConstraintParameter {
    BlockConstraintParameter {
        parameter: read_two_point(reader),
        dependency: Handle::from(reader.read_handle()),
    }
}

fn read_linear_constraint(reader: &mut DwgMergedReader) -> BlockLinearConstraintParameter {
    BlockLinearConstraintParameter {
        constraint: read_constraint(reader),
        expression_name: reader.read_variable_text(),
        expression_description: reader.read_variable_text(),
        value: reader.read_bit_double(),
        value_set: read_value_set(reader),
    }
}

fn read_offsets(reader: &mut DwgMergedReader) -> BlockActionOffsets {
    BlockActionOffsets {
        distance_multiplier: reader.read_bit_double(),
        angle_offset: reader.read_bit_double(),
        flags: reader.read_byte(),
    }
}

fn read_history_node_base(reader: &mut DwgMergedReader) -> SolidHistoryNodeBase {
    let eval = read_eval(reader);
    let major = reader.read_bit_long();
    let minor = reader.read_bit_long();
    let mut transform = [0.0; 16];
    for value in &mut transform {
        *value = reader.read_bit_double();
    }
    SolidHistoryNodeBase {
        eval,
        major,
        minor,
        transform: crate::entities::surface::transpose_matrix(transform),
        color: reader.read_cm_color(),
        step_id: reader.read_bit_long(),
        material: Handle::from(reader.read_handle()),
    }
}

pub(super) fn read_inline_history_modeler(
    reader: &mut DwgMergedReader,
) -> Option<crate::entities::solid3d::AcisData> {
    let start = reader.position_in_bits();
    if reader.read_bit() {
        reader.set_position_in_bits(start);
        return None;
    }
    let _unknown = reader.read_bit();
    if reader.read_bit_short() != 2 {
        reader.set_position_in_bits(start);
        return None;
    }
    let data_start = reader.position_in_bits();
    let available = reader.remaining_bytes();
    if available < 16 {
        reader.set_position_in_bits(start);
        return None;
    }
    let probe = reader.read_bytes(available);
    if !probe.starts_with(b"ACIS BinaryFile") && !probe.starts_with(b"ASM BinaryFile") {
        reader.set_position_in_bits(start);
        return None;
    }
    let Ok((_, used)) = crate::entities::acis::SabReader::read_with_consumed(&probe) else {
        reader.set_position_in_bits(start);
        return None;
    };
    if used == 0 || used > probe.len() {
        reader.set_position_in_bits(start);
        return None;
    }
    reader.set_position_in_bits(data_start + used as i64 * 8);
    Some(crate::entities::solid3d::AcisData::from_sab(
        probe[..used].to_vec(),
    ))
}

fn read_history_entity(
    reader: &mut DwgMergedReader,
    version: DwgVersion,
    dxf_version: DxfVersion,
) -> Option<crate::entities::EmbeddedEntity> {
    let type_code = reader.read_bit_long();
    if type_code == 0 {
        return None;
    }
    // R2007 history profiles store a REGION/3DSOLID/BODY as a bare modeler
    // body: empty bit, unknown bit, version, then a self-delimited SAB.
    // There is no bit-length prefix and no wireframe tail. Later writers
    // use the sized embedded-entity form, which does not start with the
    // ACIS/ASM signature, so that form stays on the path below.
    if matches!(type_code, 37 | 38 | 39) {
        if let Some(acis_data) = read_inline_history_modeler(reader) {
            return Some(crate::entities::EmbeddedEntity::Body {
                type_code,
                acis_data,
            });
        }
    }
    if crate::io::dwg::embedded_entity::is_body_profile(type_code) {
        let acis_data = if reader.read_bit() {
            crate::entities::solid3d::AcisData::default()
        } else {
            super::entities::read_extra_acis_data(reader, None).unwrap_or_default()
        };
        return Some(crate::entities::EmbeddedEntity::Body {
            type_code,
            acis_data,
        });
    }
    // A history node's region profile can also be stored as a modeler body
    // (cleared empty bit, then the modeler block) instead of a bit length
    // and an entity body. The body's SAB header tells the two apart.
    if type_code == super::common::OBJ_REGION as i32 {
        let start = reader.position_in_bits();
        if !reader.read_bit() {
            let body = super::entities::read_extra_acis_data(reader, None);
            if let Some(acis_data) = body.filter(|data| data.is_binary) {
                return Some(crate::entities::EmbeddedEntity::Body {
                    type_code,
                    acis_data,
                });
            }
        }
        reader.set_position_in_bits(start);
    }
    let bit_length = safe_count(reader.read_bit_long(), reader) as usize;
    crate::io::dwg::embedded_entity::read_embedded_entity_bits(
        reader,
        type_code,
        bit_length,
        version,
        dxf_version,
    )
}

fn read_history_sweep(
    reader: &mut DwgMergedReader,
    base: SolidHistoryNodeBase,
    version: DwgVersion,
    dxf_version: DxfVersion,
) -> SolidHistorySweep {
    // DWG stores the AcDbShSweepBase fields in a different order than DXF:
    // scalars, flags and a DWG-only vector first, then both matrices,
    // then the profile and path entities.
    let operation_major = reader.read_bit_long();
    let operation_minor = reader.read_bit_long();
    let direction = reader.read_3bit_double();
    let draft_angle = reader.read_bit_double();
    let start_draft_distance = reader.read_bit_double();
    let end_draft_distance = reader.read_bit_double();
    let twist_angle = reader.read_bit_double();
    let scale_factor = reader.read_bit_double();
    let align_angle = reader.read_bit_double();
    let has_align_start = reader.read_bit();
    let align_option = reader.read_bit_short().clamp(0, 255) as u8;
    let miter_option = reader.read_bit_short().clamp(0, 255) as u8;
    let align_start = reader.read_bit();
    let bank = reader.read_bit();
    let flag_294 = reader.read_bit();
    let flag_295 = reader.read_bit();
    let dwg_vector = reader.read_3bit_double();
    let flag_296 = reader.read_bit();
    let mut sweep_entity_transform = [0.0; 16];
    let mut path_entity_transform = [0.0; 16];
    for value in &mut sweep_entity_transform {
        *value = reader.read_bit_double();
    }
    for value in &mut path_entity_transform {
        *value = reader.read_bit_double();
    }
    let sweep_entity = read_history_entity(reader, version, dxf_version);
    let path_entity = read_history_entity(reader, version, dxf_version);
    SolidHistorySweep {
        base,
        operation_major,
        operation_minor,
        direction,
        sweep_entity,
        path_entity,
        draft_angle,
        start_draft_distance,
        end_draft_distance,
        scale_factor,
        twist_angle,
        align_angle,
        sweep_entity_transform: crate::entities::surface::transpose_matrix(sweep_entity_transform),
        path_entity_transform: crate::entities::surface::transpose_matrix(path_entity_transform),
        align_option,
        miter_option,
        has_align_start,
        align_start,
        bank,
        flags_294_296: [flag_294, flag_295, flag_296],
        dwg_vector,
        ..SolidHistorySweep::default()
    }
}

pub fn read_solid_history_data(
    reader: &mut DwgMergedReader,
    dxf_name: &str,
    version: DwgVersion,
    dxf_version: DxfVersion,
) -> Option<DynamicBlockData> {
    if dxf_name == "ACSH_HISTORY_CLASS" {
        return Some(DynamicBlockData::SolidHistory(SolidHistory {
            major: reader.read_bit_long(),
            minor: reader.read_bit_long(),
            owner: Handle::from(reader.read_handle()),
            history_node_id: reader.read_bit_long(),
            show_history: reader.read_bit(),
            record_history: reader.read_bit(),
        }));
    }

    if !matches!(
        dxf_name,
        "ACSH_BOX_CLASS"
            | "ACSH_WEDGE_CLASS"
            | "ACSH_SPHERE_CLASS"
            | "ACSH_CYLINDER_CLASS"
            | "ACSH_CONE_CLASS"
            | "ACSH_PYRAMID_CLASS"
            | "ACSH_TORUS_CLASS"
            | "ACSH_SUBENT_COLOR_CLASS"
            | "ACSH_SUBENT_MATERIAL_CLASS"
            | "ACSH_BOOLEAN_CLASS"
            | "ACSH_CHAMFER_CLASS"
            | "ACSH_FILLET_CLASS"
            | "ACSH_BREP_CLASS"
            | "ACSH_SWEEP_CLASS"
            | "ACSH_EXTRUSION_CLASS"
            | "ACSH_LOFT_CLASS"
            | "ACSH_REVOLVE_CLASS"
    ) {
        return None;
    }

    let base = read_history_node_base(reader);
    let operation = match dxf_name {
        "ACSH_BOX_CLASS" | "ACSH_WEDGE_CLASS" => {
            let value = SolidHistoryBox {
                base,
                operation_major: reader.read_bit_long(),
                operation_minor: reader.read_bit_long(),
                length: reader.read_bit_double(),
                width: reader.read_bit_double(),
                height: reader.read_bit_double(),
            };
            if dxf_name == "ACSH_BOX_CLASS" {
                SolidHistoryOperation::Box(Box::new(value))
            } else {
                SolidHistoryOperation::Wedge(Box::new(value))
            }
        }
        "ACSH_SPHERE_CLASS" => SolidHistoryOperation::Sphere(Box::new(SolidHistorySphere {
            base,
            operation_major: reader.read_bit_long(),
            operation_minor: reader.read_bit_long(),
            radius: reader.read_bit_double(),
        })),
        "ACSH_CYLINDER_CLASS" => SolidHistoryOperation::Cylinder(Box::new(SolidHistoryCylinder {
            base,
            operation_major: reader.read_bit_long(),
            operation_minor: reader.read_bit_long(),
            height: reader.read_bit_double(),
            major_radius: reader.read_bit_double(),
            minor_radius: reader.read_bit_double(),
            x_radius: reader.read_bit_double(),
        })),
        "ACSH_CONE_CLASS" => SolidHistoryOperation::Cone(Box::new(SolidHistoryCone {
            base,
            operation_major: reader.read_bit_long(),
            operation_minor: reader.read_bit_long(),
            height: reader.read_bit_double(),
            base_x_radius: reader.read_bit_double(),
            base_y_radius: reader.read_bit_double(),
            top_radius: reader.read_bit_double(),
        })),
        "ACSH_PYRAMID_CLASS" => SolidHistoryOperation::Pyramid(Box::new(SolidHistoryPyramid {
            base,
            operation_major: reader.read_bit_long(),
            operation_minor: reader.read_bit_long(),
            height: reader.read_bit_double(),
            sides: reader.read_bit_long(),
            radius: reader.read_bit_double(),
            top_radius: reader.read_bit_double(),
        })),
        "ACSH_SUBENT_COLOR_CLASS" => {
            SolidHistoryOperation::SubentColor(Box::new(SolidHistorySubentColor {
                base,
                operation_major: reader.read_bit_long(),
                operation_minor: reader.read_bit_long(),
                ordinal: reader.read_bit_long(),
                operand: reader.read_bit_long(),
                enabled: reader.read_bit(),
                color: reader.read_cm_color(),
            }))
        }
        "ACSH_SUBENT_MATERIAL_CLASS" => {
            SolidHistoryOperation::SubentMaterial(Box::new(SolidHistorySubentMaterial {
                base,
                operation_major: reader.read_bit_long(),
                operation_minor: reader.read_bit_long(),
                ordinal: reader.read_bit_long(),
                operand: reader.read_bit_long(),
                material: Handle::from(reader.read_handle()),
            }))
        }
        "ACSH_TORUS_CLASS" => SolidHistoryOperation::Torus(Box::new(SolidHistoryTorus {
            base,
            operation_major: reader.read_bit_long(),
            operation_minor: reader.read_bit_long(),
            major_radius: reader.read_bit_double(),
            minor_radius: reader.read_bit_double(),
        })),
        "ACSH_BOOLEAN_CLASS" => SolidHistoryOperation::Boolean(Box::new(SolidHistoryBoolean {
            base,
            operation_major: reader.read_bit_long(),
            operation_minor: reader.read_bit_long(),
            operation: reader.read_byte(),
            first_operand: reader.read_bit_long(),
            second_operand: reader.read_bit_long(),
        })),
        "ACSH_CHAMFER_CLASS" => {
            let operation_major = reader.read_bit_long();
            let operation_minor = reader.read_bit_long();
            let method = reader.read_bit_long();
            let base_distance = reader.read_bit_double();
            let other_distance = reader.read_bit_double();
            let count = safe_count(reader.read_bit_long(), reader);
            let mut edges = Vec::with_capacity(count as usize);
            for _ in 0..count {
                edges.push(reader.read_bit_long());
            }
            SolidHistoryOperation::Chamfer(Box::new(SolidHistoryChamfer {
                base,
                operation_major,
                operation_minor,
                method,
                base_distance,
                other_distance,
                edges,
                base_face: reader.read_bit_long(),
            }))
        }
        "ACSH_FILLET_CLASS" => {
            let operation_major = reader.read_bit_long();
            let operation_minor = reader.read_bit_long();
            let method = reader.read_bit_long();
            let edge_count = safe_count(reader.read_bit_long(), reader);
            let mut edges = Vec::with_capacity(edge_count as usize);
            for _ in 0..edge_count {
                edges.push(reader.read_bit_long());
            }
            let radius_count = safe_count(reader.read_bit_long(), reader);
            let mut radii = Vec::with_capacity(radius_count as usize);
            for _ in 0..radius_count {
                radii.push(reader.read_bit_double());
            }
            // Each setback list directly follows its own count.
            let start_count = safe_count(reader.read_bit_long(), reader);
            let mut start_setbacks = Vec::with_capacity(start_count as usize);
            for _ in 0..start_count {
                start_setbacks.push(reader.read_bit_double());
            }
            let end_count = safe_count(reader.read_bit_long(), reader);
            let mut end_setbacks = Vec::with_capacity(end_count as usize);
            for _ in 0..end_count {
                end_setbacks.push(reader.read_bit_double());
            }
            SolidHistoryOperation::Fillet(Box::new(SolidHistoryFillet {
                base,
                operation_major,
                operation_minor,
                method,
                edges,
                radii,
                start_setbacks,
                end_setbacks,
            }))
        }
        "ACSH_BREP_CLASS" => {
            // Like the loft record, the DWG record has no operation version
            // of its own; DXF repeats the node version there.
            let operation_major = base.major;
            let operation_minor = base.minor;
            let data = super::entities::read_history_acis_entity(reader, version, dxf_version);
            let mut acis_data = crate::entities::AcisData::new();
            acis_data.sat_data = data.sat_data;
            acis_data.sab_data = data.sab_data;
            acis_data.is_binary = data.is_binary;
            acis_data.revision = data.revision;
            acis_data.materials = data.materials;
            acis_data.wireframe_data_present = data.wireframe_data_present;
            acis_data.wireframe_point_present = data.wireframe_point_present;
            acis_data.wireframe_isoline_present = data.wireframe_isoline_present;
            acis_data.acis_empty_bit = data.acis_empty_bit;
            acis_data.extra_acis_data = data.extra_acis_data.map(Box::new);
            acis_data.wireframe_isolines = data.isolines;
            SolidHistoryOperation::Brep(Box::new(SolidHistoryBrep {
                base,
                operation_major,
                operation_minor,
                acis_data,
            }))
        }
        "ACSH_SWEEP_CLASS" => {
            SolidHistoryOperation::Sweep(Box::new(read_history_sweep(reader, base, version, dxf_version)))
        }
        "ACSH_EXTRUSION_CLASS" => {
            SolidHistoryOperation::Extrusion(Box::new(read_history_sweep(reader, base, version, dxf_version)))
        }
        "ACSH_LOFT_CLASS" => {
            // The DWG record has no operation version of its own; DXF repeats
            // the node version there.
            let cross_count = safe_count(reader.read_bit_long(), reader);
            let mut cross_sections = Vec::with_capacity(cross_count as usize);
            for _ in 0..cross_count {
                if let Some(entity) = read_history_entity(reader, version, dxf_version) {
                    cross_sections.push(entity);
                }
            }
            let guide_count = safe_count(reader.read_bit_long(), reader);
            let mut guides = Vec::with_capacity(guide_count as usize);
            for _ in 0..guide_count {
                if let Some(entity) = read_history_entity(reader, version, dxf_version) {
                    guides.push(entity);
                }
            }
            let path_entity = read_history_entity(reader, version, dxf_version);
            let start_draft_angle = reader.read_bit_double();
            let end_draft_angle = reader.read_bit_double();
            let start_magnitude = reader.read_bit_double();
            let end_magnitude = reader.read_bit_double();
            let mut flags = [false; 8];
            for flag in &mut flags {
                *flag = reader.read_bit();
            }
            let surface_option = reader.read_bit_long();
            SolidHistoryOperation::Loft(Box::new(SolidHistoryLoft {
                operation_major: base.major,
                operation_minor: base.minor,
                base,
                cross_sections,
                guides,
                parameters: None,
                path_entity,
                options: SolidHistoryLoftOptions {
                    surface_option,
                    start_draft_angle,
                    end_draft_angle,
                    start_magnitude,
                    end_magnitude,
                    flags,
                },
            }))
        }
        "ACSH_REVOLVE_CLASS" => {
            let operation_major = reader.read_bit_long();
            let operation_minor = reader.read_bit_long();
            let axis_point = reader.read_3bit_double();
            let direction = reader.read_3bit_double();
            let revolve_angle = reader.read_bit_double();
            let start_angle = reader.read_bit_double();
            let draft_angle = reader.read_bit_double();
            let field_44 = reader.read_bit_double();
            let field_45 = reader.read_bit_double();
            let twist_angle = reader.read_bit_double();
            let flag_290 = reader.read_bit();
            let close_to_axis = reader.read_bit();
            let sweep_entity = read_history_entity(reader, version, dxf_version);
            SolidHistoryOperation::Revolve(Box::new(SolidHistoryRevolve {
                base,
                operation_major,
                operation_minor,
                axis_point,
                direction,
                revolve_angle,
                start_angle,
                draft_angle,
                field_44,
                field_45,
                twist_angle,
                flag_290,
                close_to_axis,
                sweep_entity,
            }))
        }
        _ => return None,
    };
    Some(DynamicBlockData::SolidHistoryNode(operation))
}

/// The type of a properties table's value that holds nothing: an empty cell,
/// or a column without a value.
const PROPERTIES_TABLE_NO_VALUE: i16 = -9999;

/// Reads one typed value of a properties table into its DXF groups: the type
/// (group 170), then the value in the group of that type. An empty value is
/// the type alone. `None` for a type this reader does not know: the length of
/// its value is unknown, so nothing after it can be read.
fn read_properties_table_value(
    reader: &mut DwgMergedReader,
    fields: &mut Vec<BlockPropertiesTableField>,
) -> Option<()> {
    let value_type = reader.read_bit_short();
    fields.push(BlockPropertiesTableField {
        code: 170,
        value: BlockPropertiesTableValue::Integer(i64::from(value_type)),
    });
    let (code, value) = match value_type {
        PROPERTIES_TABLE_NO_VALUE => return Some(()),
        40 => (
            140,
            BlockPropertiesTableValue::Real(reader.read_bit_double()),
        ),
        1 => (
            300,
            BlockPropertiesTableValue::Text(reader.read_variable_text()),
        ),
        90 => (
            90,
            BlockPropertiesTableValue::Integer(i64::from(reader.read_bit_long())),
        ),
        70 => (
            170,
            BlockPropertiesTableValue::Integer(i64::from(reader.read_bit_short())),
        ),
        91 => (
            340,
            BlockPropertiesTableValue::Handle(Handle::from(reader.read_handle())),
        ),
        290 => (290, BlockPropertiesTableValue::Boolean(reader.read_bit())),
        _ => return None,
    };
    fields.push(BlockPropertiesTableField { code, value });
    Some(())
}

pub fn read_dynamic_block_data(
    reader: &mut DwgMergedReader,
    dxf_name: &str,
) -> Option<DynamicBlockData> {
    let data = match dxf_name.to_ascii_uppercase().as_str() {
        "ACDB_BLOCKREPRESENTATION_DATA"
        | "BLOCKREPRESENTATION"
        | "ACDB_DYNAMICBLOCKPURGEPREVENTER_VERSION"
        | "DYNAMICBLOCKPURGEPREVENTER" => {
            DynamicBlockData::Representation(BlockRepresentationData {
                flags: reader.read_bit_short(),
                block: Handle::from(reader.read_handle()),
            })
        }
        "DYNAMICBLOCKPROXYNODE" | "ACDB_DYNAMICBLOCKPROXYNODE" => {
            DynamicBlockData::ProxyNode(read_eval(reader))
        }
        "BLOCKGRIPLOCATIONCOMPONENT" => {
            DynamicBlockData::GripLocationComponent(BlockGripExpression {
                eval: read_eval(reader),
                grip_type: reader.read_bit_long(),
                expression: reader.read_variable_text(),
            })
        }
        "BLOCKALIGNMENTGRIP" => DynamicBlockData::AlignmentGrip(Box::new(BlockOrientedGrip {
            grip: read_grip(reader),
            orientation: reader.read_3bit_double(),
        })),
        "BLOCKFLIPGRIP" => DynamicBlockData::FlipGrip(Box::new(BlockFlipGrip {
            grip: read_grip(reader),
            combined_state: reader.read_bit_long(),
            orientation: reader.read_3bit_double(),
        })),
        "BLOCKLINEARGRIP" => DynamicBlockData::LinearGrip(Box::new(BlockOrientedGrip {
            grip: read_grip(reader),
            orientation: reader.read_3bit_double(),
        })),
        "BLOCKLOOKUPGRIP" => DynamicBlockData::LookupGrip(read_grip(reader)),
        "BLOCKPOLARGRIP" => DynamicBlockData::PolarGrip(read_grip(reader)),
        "BLOCKROTATIONGRIP" => DynamicBlockData::RotationGrip(read_grip(reader)),
        "BLOCKVISIBILITYGRIP" => DynamicBlockData::VisibilityGrip(read_grip(reader)),
        "BLOCKXYGRIP" => DynamicBlockData::XYGrip(read_grip(reader)),
        "BLOCKPROPERTIESTABLEGRIP" => DynamicBlockData::PropertiesTableGrip(read_grip(reader)),
        "BLOCKALIGNMENTPARAMETER" => {
            DynamicBlockData::AlignmentParameter(Box::new(BlockAlignmentParameter {
                parameter: read_two_point(reader),
                align_perpendicular: reader.read_bit(),
            }))
        }
        "BLOCKBASEPOINTPARAMETER" => {
            DynamicBlockData::BasePointParameter(Box::new(BlockBasePointParameter {
                parameter: read_one_point(reader),
                point: reader.read_3bit_double(),
                base_point: reader.read_3bit_double(),
            }))
        }
        "BLOCKFLIPPARAMETER" => DynamicBlockData::FlipParameter(Box::new(BlockFlipParameter {
            parameter: read_two_point(reader),
            flip_label: reader.read_variable_text(),
            flip_label_description: reader.read_variable_text(),
            base_state_label: reader.read_variable_text(),
            flipped_state_label: reader.read_variable_text(),
            definition_label_point: reader.read_3bit_double(),
            flags_96: reader.read_bit_long(),
            tooltip: reader.read_variable_text(),
        })),
        "BLOCKLINEARPARAMETER" => DynamicBlockData::LinearParameter(Box::new(BlockLinearParameter {
            parameter: read_two_point(reader),
            distance_name: reader.read_variable_text(),
            distance_description: reader.read_variable_text(),
            distance: reader.read_bit_double(),
            value_set: read_value_set(reader),
        })),
        "BLOCKLOOKUPPARAMETER" => DynamicBlockData::LookupParameter(Box::new(BlockLookupParameter {
            parameter: read_one_point(reader),
            index: reader.read_bit_long(),
            lookup_name: reader.read_variable_text(),
            lookup_description: reader.read_variable_text(),
        })),
        "BLOCKPOINTPARAMETER" => DynamicBlockData::PointParameter(Box::new(BlockPointParameter {
            parameter: read_one_point(reader),
            position_name: reader.read_variable_text(),
            position_description: reader.read_variable_text(),
            definition_label_point: reader.read_3bit_double(),
        })),
        "BLOCKPOLARPARAMETER" => DynamicBlockData::PolarParameter(Box::new(BlockPolarParameter {
            parameter: read_two_point(reader),
            distance_name: reader.read_variable_text(),
            distance_description: reader.read_variable_text(),
            angle_name: reader.read_variable_text(),
            angle_description: reader.read_variable_text(),
            offset: reader.read_bit_double(),
            distance_value_set: read_value_set(reader),
            angle_value_set: read_value_set(reader),
        })),
        "BLOCKROTATIONPARAMETER" => DynamicBlockData::RotationParameter(Box::new(BlockRotationParameter {
            parameter: read_two_point(reader),
            definition_base_angle_point: reader.read_3bit_double(),
            angle_name: reader.read_variable_text(),
            angle_description: reader.read_variable_text(),
            angle: reader.read_bit_double(),
            value_set: read_value_set(reader),
        })),
        "BLOCKXYPARAMETER" => DynamicBlockData::XYParameter(Box::new(BlockXYParameter {
            parameter: read_two_point(reader),
            y_label: reader.read_variable_text(),
            x_label: reader.read_variable_text(),
            y_label_description: reader.read_variable_text(),
            x_label_description: reader.read_variable_text(),
            x_value: reader.read_bit_double(),
            y_value: reader.read_bit_double(),
            x_value_set: read_value_set(reader),
            y_value_set: read_value_set(reader),
        })),
        "BLOCKUSERPARAMETER" => {
            let parameter = read_one_point(reader);
            let flags = reader.read_bit_short();
            let associated_variable = Handle::from(reader.read_handle());
            let expression = reader.read_variable_text();
            let value_code = reader.read_bit_short();
            DynamicBlockData::UserParameter(Box::new(BlockUserParameter {
                parameter,
                flags,
                associated_variable,
                expression,
                value_code,
                value: read_eval_value(reader, value_code),
                value_type: reader.read_bit_short(),
            }))
        }
        "BLOCKANGULARCONSTRAINTPARAMETERENTITY" => {
            DynamicBlockData::AngularConstraintParameterEntity(
                Box::new(BlockAngularConstraintParameterEntity {
                    constraint: read_constraint(reader),
                    center_point: reader.read_3bit_double(),
                    label_point: reader.read_3bit_double(),
                    expression_name: reader.read_variable_text(),
                    expression_description: reader.read_variable_text(),
                    angle: reader.read_bit_double(),
                    orientation_on_both_grips: reader.read_bit(),
                    value_set: read_value_set(reader),
                }),
            )
        }
        "BLOCKANGULARCONSTRAINTPARAMETER" => {
            DynamicBlockData::AngularConstraintParameter(Box::new(BlockAngularConstraintParameter {
                constraint: read_constraint(reader),
                center_point: reader.read_3bit_double(),
                end_point: reader.read_3bit_double(),
                expression_name: reader.read_variable_text(),
                expression_description: reader.read_variable_text(),
                angle: reader.read_bit_double(),
                orientation_on_both_grips: reader.read_bit(),
                value_set: read_value_set(reader),
            }))
        }
        "BLOCKDIAMETRICCONSTRAINTPARAMETER" => {
            DynamicBlockData::DiametricConstraintParameter(Box::new(BlockDistanceConstraintParameter {
                constraint: read_constraint(reader),
                expression_name: reader.read_variable_text(),
                expression_description: reader.read_variable_text(),
                distance: reader.read_bit_double(),
                value_set: read_value_set(reader),
            }))
        }
        "BLOCKRADIALCONSTRAINTPARAMETER" => {
            DynamicBlockData::RadialConstraintParameter(Box::new(BlockDistanceConstraintParameter {
                constraint: read_constraint(reader),
                expression_name: reader.read_variable_text(),
                expression_description: reader.read_variable_text(),
                distance: reader.read_bit_double(),
                value_set: read_value_set(reader),
            }))
        }
        "BLOCKALIGNEDCONSTRAINTPARAMETER" => {
            DynamicBlockData::AlignedConstraintParameter(Box::new(read_linear_constraint(reader)))
        }
        "BLOCKLINEARCONSTRAINTPARAMETER" => {
            DynamicBlockData::LinearConstraintParameter(Box::new(read_linear_constraint(reader)))
        }
        "BLOCKHORIZONTALCONSTRAINTPARAMETER" => {
            DynamicBlockData::HorizontalConstraintParameter(Box::new(read_linear_constraint(reader)))
        }
        "BLOCKVERTICALCONSTRAINTPARAMETER" => {
            DynamicBlockData::VerticalConstraintParameter(Box::new(read_linear_constraint(reader)))
        }
        "ACDBBLOCKPARAMDEPENDENCYBODY" | "BLOCKPARAMDEPENDENCYBODY" => {
            DynamicBlockData::ParameterDependencyBody(BlockParameterDependencyBody {
                dependency_body_version: reader.read_bit_short(),
                dimension_base_version: reader.read_bit_short(),
                name: reader.read_variable_text(),
                class_version: reader.read_bit_short(),
            })
        }
        "BLOCKMOVEACTION" => DynamicBlockData::MoveAction(Box::new(BlockMoveAction {
            action: read_action(reader),
            connections: [read_connection(reader), read_connection(reader)],
            offsets: read_offsets(reader),
        })),
        "BLOCKFLIPACTION" => DynamicBlockData::FlipAction(Box::new(BlockFlipAction {
            action: read_action(reader),
            connections: [
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
            ],
        })),
        "BLOCKROTATEACTION" => DynamicBlockData::RotateAction(Box::new(BlockBasePointAction {
            action: read_action_with_base(reader),
            connections: vec![read_connection(reader)],
            dwg_tail_byte: 0,
        })),
        "BLOCKSCALEACTION" => DynamicBlockData::ScaleAction(Box::new(BlockBasePointAction {
            action: read_action_with_base(reader),
            connections: vec![
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
            ],
            dwg_tail_byte: if reader.main_remaining_bits() >= 8 {
                reader.read_byte()
            } else {
                0
            },
        })),
        "BLOCKARRAYACTION" => DynamicBlockData::ArrayAction(Box::new(BlockArrayAction {
            action: read_action(reader),
            connections: [
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
            ],
            row_offset: reader.read_bit_double(),
            column_offset: reader.read_bit_double(),
        })),
        "BLOCKLOOKUPACTION" => {
            let action = read_action(reader);
            let row_count = reader.read_bit_long();
            let column_count = reader.read_bit_long();
            let count = safe_count(row_count.saturating_mul(column_count), reader);
            let mut expressions = Vec::with_capacity(count as usize);
            for _ in 0..count {
                expressions.push(reader.read_variable_text());
            }
            let mut columns = Vec::with_capacity(safe_count(column_count, reader) as usize);
            for _ in 0..safe_count(column_count, reader) {
                columns.push(BlockLookupColumn {
                    node_id: reader.read_bit_long(),
                    value_type: reader.read_bit_long(),
                    property_type: reader.read_bit_long(),
                    lookup_property: reader.read_bit(),
                    unmatched_name: reader.read_variable_text(),
                    writable: reader.read_bit(),
                    connection_name: reader.read_variable_text(),
                });
            }
            DynamicBlockData::LookupAction(Box::new(BlockLookupAction {
                action,
                row_count,
                column_count,
                expressions,
                columns,
                flag_280: reader.read_bit(),
            }))
        }
        "BLOCKSTRETCHACTION" => {
            let action = read_action(reader);
            let connections = [read_connection(reader), read_connection(reader)];
            let point_count = safe_count(reader.read_bit_long(), reader);
            let mut points = Vec::with_capacity(point_count as usize);
            for _ in 0..point_count {
                points.push(reader.read_2raw_double());
            }
            let handle_count = safe_count(reader.read_bit_long(), reader);
            let mut handles = Vec::with_capacity(handle_count as usize);
            for _ in 0..handle_count {
                let handle = Handle::from(reader.read_handle());
                let count = safe_count(reader.read_bit_short() as i32, reader);
                let mut indexes = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    indexes.push(reader.read_bit_long());
                }
                handles.push(BlockStretchHandle { handle, indexes });
            }
            let code_count = safe_count(reader.read_bit_long(), reader);
            let mut codes = Vec::with_capacity(code_count as usize);
            for _ in 0..code_count {
                let code = reader.read_bit_long();
                let count = safe_count(reader.read_bit_short() as i32, reader);
                let mut indexes = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    indexes.push(reader.read_bit_long());
                }
                codes.push(BlockStretchCode { code, indexes });
            }
            DynamicBlockData::StretchAction(Box::new(BlockStretchAction {
                action,
                connections,
                points,
                handles,
                codes,
                offsets: read_offsets(reader),
            }))
        }
        "BLOCKPOLARSTRETCHACTION" => {
            let action = read_action(reader);
            let connections = [
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
                read_connection(reader),
            ];
            let point_count = safe_count(reader.read_bit_long(), reader);
            let mut points = Vec::with_capacity(point_count as usize);
            for _ in 0..point_count {
                points.push(reader.read_2raw_double());
            }
            let handle_count = safe_count(reader.read_bit_long(), reader);
            let mut handles = Vec::with_capacity(handle_count as usize);
            for _ in 0..handle_count {
                handles.push(Handle::from(reader.read_handle()));
            }
            let binding_count = safe_count(reader.read_bit_long(), reader);
            let mut bindings = Vec::with_capacity(binding_count as usize);
            for _ in 0..binding_count {
                let handle = Handle::from(reader.read_handle());
                let count = safe_count(reader.read_bit_long(), reader);
                let indexes = (0..count).map(|_| reader.read_bit_long()).collect();
                bindings.push(BlockStretchHandle { handle, indexes });
            }
            let code_count = safe_count(reader.read_bit_long(), reader);
            let mut codes = Vec::with_capacity(code_count as usize);
            for _ in 0..code_count {
                let code = reader.read_bit_long();
                let count = safe_count(reader.read_bit_long(), reader);
                let indexes = (0..count).map(|_| reader.read_bit_long()).collect();
                codes.push(BlockStretchCode { code, indexes });
            }
            let distance_multiplier = reader.read_bit_double();
            let angle_offset = reader.read_bit_double();
            let extra_count = safe_count(reader.read_bit_long(), reader);
            let extra = (0..extra_count).map(|_| reader.read_bit_long()).collect();
            DynamicBlockData::PolarStretchAction(Box::new(BlockPolarStretchAction {
                action,
                connections,
                points,
                handles,
                bindings,
                codes,
                distance_multiplier,
                angle_offset,
                extra,
            }))
        }
        // The table's ordered subclass fields are retained verbatim at the
        // DXF level; this decoder maps the fixed DWG structure back to that list.
        "BLOCKPROPERTIESTABLE" => {
            let parameter = read_one_point(reader);
            let mut fields = Vec::new();
            macro_rules! integer {
                ($code:expr, $value:expr) => {
                    fields.push(BlockPropertiesTableField {
                        code: $code,
                        value: BlockPropertiesTableValue::Integer(i64::from($value)),
                    })
                };
            }
            integer!(90, reader.read_bit_long());
            for code in [300, 301] {
                fields.push(BlockPropertiesTableField {
                    code,
                    value: BlockPropertiesTableValue::Text(reader.read_variable_text()),
                });
            }
            let column_count = safe_count(reader.read_bit_long(), reader);
            integer!(91, column_count);
            for _column in 0..column_count {
                // Each column stores two parameter handles: one before its
                // metadata and one after. DXF group 340 keeps that order.
                fields.push(BlockPropertiesTableField {
                    code: 340,
                    value: BlockPropertiesTableValue::Handle(Handle::from(reader.read_handle())),
                });
                for code in [170, 171] {
                    fields.push(BlockPropertiesTableField {
                        code,
                        value: BlockPropertiesTableValue::Integer(i64::from(
                            reader.read_bit_short(),
                        )),
                    });
                }
                for code in [300, 301] {
                    fields.push(BlockPropertiesTableField {
                        code,
                        value: BlockPropertiesTableValue::Text(reader.read_variable_text()),
                    });
                }
                integer!(90, reader.read_bit_long());
                // Two typed values, each a type and the value in that type's
                // form, as a row's cells are stored.
                for _ in 0..2 {
                    read_properties_table_value(reader, &mut fields)?;
                }
                for code in 290..=294 {
                    fields.push(BlockPropertiesTableField {
                        code,
                        value: BlockPropertiesTableValue::Boolean(reader.read_bit()),
                    });
                }
                fields.push(BlockPropertiesTableField {
                    code: 302,
                    value: BlockPropertiesTableValue::Text(reader.read_variable_text()),
                });
                fields.push(BlockPropertiesTableField {
                    code: 340,
                    value: BlockPropertiesTableValue::Handle(Handle::from(reader.read_handle())),
                });
            }
            let row_count = safe_count(reader.read_bit_long(), reader);
            integer!(92, row_count);
            for _ in 0..row_count {
                integer!(90, reader.read_bit_long());
                for _ in 0..column_count {
                    read_properties_table_value(reader, &mut fields)?;
                }
            }
            integer!(93, reader.read_bit_long());
            for code in 290..=292 {
                fields.push(BlockPropertiesTableField {
                    code,
                    value: BlockPropertiesTableValue::Boolean(reader.read_bit()),
                });
            }
            DynamicBlockData::PropertiesTable(Box::new(BlockPropertiesTable { parameter, fields }))
        }
        "EVALUATION_GRAPH" | "ACAD_EVALUATION_GRAPH" => {
            let first_node_id = reader.read_bit_long();
            let first_node_id_copy = reader.read_bit_long();
            let node_count = safe_count(reader.read_bit_long(), reader);
            let mut nodes = Vec::with_capacity(node_count as usize);
            for _ in 0..node_count {
                let id = reader.read_bit_long();
                let edge_flags = reader.read_bit_long();
                let next_id = reader.read_bit_long();
                let expression = Handle::from(reader.read_handle());
                let mut node_data = [0; 4];
                for value in &mut node_data {
                    *value = reader.read_bit_long();
                }
                nodes.push(BlockEvaluationNode {
                    id,
                    edge_flags,
                    next_id,
                    expression,
                    node_data,
                    active_cycles: None,
                });
            }
            let edge_count = safe_count(reader.read_bit_long(), reader);
            let mut edges = Vec::with_capacity(edge_count as usize);
            for _ in 0..edge_count {
                let id = reader.read_bit_long();
                let next_id = reader.read_bit_long();
                let incoming_edge = reader.read_bit_long();
                let source_node = reader.read_bit_long();
                let destination_node = reader.read_bit_long();
                let mut outgoing_edges = [0; 5];
                for value in &mut outgoing_edges {
                    *value = reader.read_bit_long();
                }
                edges.push(BlockEvaluationEdge {
                    id,
                    next_id,
                    incoming_edge,
                    source_node,
                    destination_node,
                    outgoing_edges,
                });
            }
            DynamicBlockData::EvaluationGraph(BlockEvaluationGraph {
                first_node_id,
                first_node_id_copy,
                nodes,
                edges,
            })
        }
        _ => return None,
    };
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::read_history_entity;
    use crate::entities::EmbeddedEntity;
    use crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
    use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
    use crate::io::dwg::dwg_version::DwgVersion;
    use crate::types::DxfVersion;

    #[test]
    fn r2007_history_region_is_a_bare_sab_without_a_bit_length() {
        let sab = crate::entities::acis::SabWriter::write(
            &crate::entities::acis::primitives::build_box([0.0, 0.0, 0.0], 1.0, 1.0, 1.0),
        );
        let dwg = DwgVersion::AC21;
        let dxf = DxfVersion::AC1021;
        let mut writer = DwgMergedWriter::new(dwg, dxf);
        writer.write_bit_long(37); // REGION
        writer.write_bit(false); // body present
        writer.write_bit(false);
        writer.write_bit_short(2);
        writer.write_bytes(&sab);
        writer.write_bit_long(0); // no path entity
        let mut reader = DwgMergedReader::new(writer.merge(), dxf, writer.handle_start_bits());
        let profile = read_history_entity(&mut reader, dwg, dxf).expect("profile");
        // `Region` would be saved in the sized form this record does not use.
        let EmbeddedEntity::Body {
            type_code: 37,
            acis_data,
        } = profile
        else {
            panic!("profile should keep the bare modeler body form");
        };
        assert_eq!(acis_data.sab_data, sab);
        assert!(read_history_entity(&mut reader, dwg, dxf).is_none());
        reader.check_error().expect("history profile");
    }
}
