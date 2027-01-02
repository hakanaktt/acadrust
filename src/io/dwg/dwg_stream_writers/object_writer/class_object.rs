//! Writers for native class-registered non-graphical objects.

use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::objects::*;

use super::DwgObjectWriter;

impl DwgObjectWriter<'_> {
    pub(super) fn write_class_object(&mut self, object: &ClassObject) {
        if matches!(&object.data, ClassObjectData::VbaProject(_)) && !self.version.r2000_plus() {
            return;
        }
        let type_code = if matches!(&object.data, ClassObjectData::VbaProject(_)) {
            crate::io::dwg::dwg_stream_readers::object_reader::common::OBJ_VBA_PROJECT
        } else {
            self.class_type_code(object.dxf_name(), 500)
        };
        if matches!(
            &object.data,
            ClassObjectData::ViewRep(_)
                | ClassObjectData::ObjectDataDescriptor(_)
                | ClassObjectData::ObjectDataRecord(_)
        ) {
            self.write_common_non_entity_data_relative_owner(
                type_code,
                object.handle,
                object.owner,
                &object.reactors,
                &object.xdictionary_handle,
            );
        } else {
            self.write_common_non_entity_data(
                type_code,
                object.handle,
                object.owner,
                &object.reactors,
                &object.xdictionary_handle,
            );
        }
        self.write_class_object_data(&object.data);
        self.register_object(object.handle);
    }

    /// Map 3D's `CIrdBaseRecord`, whose length counts two bytes more than
    /// the payload it stores.
    fn write_object_data_payload(&mut self, record: bool, payload: &[u8]) {
        self.writer.write_bit_short(516);
        self.writer.write_bit_long(record as i32);
        self.writer.write_bit_long(0);
        self.writer.write_bit_long(payload.len() as i32 + 2);
        self.writer.write_bytes(payload);
    }

    /// `write_predefined_bit`: see `read_render_settings` in the reader; only
    /// plain RENDERSETTINGS carries the R2013+ flag right after
    /// `display_index`. The class version is stored as is in every version.
    fn write_render_settings_data(&mut self, value: &RenderSettings, write_predefined_bit: bool) {
        self.writer.write_bit_long(value.class_version);
        self.writer.write_variable_text(&value.name);
        self.writer.write_bit(value.fog_enabled);
        self.writer.write_bit(value.fog_background_enabled);
        self.writer.write_bit(value.backfaces_enabled);
        self.writer.write_bit(value.environment_image_enabled);
        self.writer
            .write_variable_text(&value.environment_image_filename);
        self.writer.write_variable_text(&value.description);
        self.writer.write_bit_long(value.display_index);
        if write_predefined_bit {
            self.writer.write_bit(value.has_predefined);
        }
    }

    fn write_point_cloud_definition(&mut self, value: &PointCloudDefinition) {
        self.writer.write_bit_long(value.class_version);
        self.writer.write_variable_text(&value.source_filename);
        self.writer.write_bit(value.is_loaded);
        self.writer.write_raw_long(value.point_count as i32);
        self.writer.write_raw_long((value.point_count >> 32) as i32);
        self.writer.write_3bit_double(value.extents_min);
        self.writer.write_3bit_double(value.extents_max);
    }

    fn write_point_cloud_ramps(&mut self, ramps: &[PointCloudColorRamp]) {
        self.writer.write_bit_long(ramps.len() as i32);
        for ramp in ramps {
            self.writer.write_variable_text(&ramp.id);
            self.writer.write_bit_short(ramp.class_version);
            self.writer.write_bit_long(ramp.colors.len() as i32);
            for color in &ramp.colors {
                self.writer.write_bit_long(color.color);
                self.writer.write_bit(color.visible);
            }
            self.writer.write_variable_text(&ramp.name);
        }
    }

    fn write_view_rep_handle(&mut self, kind: DwgReferenceType, value: crate::types::Handle) {
        self.writer.write_handle(kind, value.value());
    }

    fn write_view_rep_geometry(&mut self, value: &ViewRepSketchGeometry) {
        match value {
            ViewRepSketchGeometry::None => self.writer.write_bit_long(0),
            ViewRepSketchGeometry::Line {
                type_code,
                first,
                second,
            } => {
                self.writer.write_bit_long(*type_code);
                self.writer.write_3bit_double(*first);
                self.writer.write_3bit_double(*second);
            }
            ViewRepSketchGeometry::Circle {
                type_code,
                center,
                normal,
                direction,
                radius,
                start_parameter,
                end_parameter,
                reserved,
            } => {
                self.writer.write_bit_long(*type_code);
                self.writer.write_3bit_double(*center);
                self.writer.write_3bit_double(*normal);
                self.writer.write_3bit_double(*direction);
                self.writer.write_bit_double(*radius);
                self.writer.write_bit_double(*start_parameter);
                self.writer.write_bit_double(*end_parameter);
                self.writer.write_bit_double(*reserved);
            }
            ViewRepSketchGeometry::Nurb {
                type_code,
                flags,
                degree,
                tolerance,
                knot_header,
                knots,
                weight_header,
                weights,
                point_header,
                control_points,
            } => {
                self.writer.write_bit_long(*type_code);
                self.writer.write_bit(flags[0]);
                self.writer.write_bit(flags[1]);
                self.writer.write_bit_short(*degree as i16);
                self.writer.write_bit_double(*tolerance);
                for item in knot_header {
                    self.writer.write_bit_long(*item);
                }
                for item in knots {
                    self.writer.write_bit_double(*item);
                }
                for item in weight_header {
                    self.writer.write_bit_long(*item);
                }
                for item in weights {
                    self.writer.write_bit_double(*item);
                }
                for item in point_header {
                    self.writer.write_bit_long(*item);
                }
                for item in control_points {
                    self.writer.write_3bit_double(*item);
                }
            }
        }
    }

    /// A model geometry block's header (its sketches follow separately).
    fn write_view_rep_model(&mut self, model: &ViewRepModelGeometry) {
        self.writer.write_bit_long_long(model.model_id);
        self.writer.write_bit_long(model.guid.data1);
        self.writer.write_bit_short(model.guid.data2);
        self.writer.write_bit_short(model.guid.data3);
        for item in model.guid.data4 {
            self.writer.write_byte(item);
        }
        self.writer.write_byte(model.marker);
        for item in model.transform {
            self.writer.write_bit_double(item);
        }
        self.writer.write_bit_long(model.transform_version);
        self.writer.write_bit_long_long(model.database_id);
        self.writer.write_bit_long(model.geometry_version);
        self.writer.write_bit_long(model.geometry_marker);
    }

    fn write_view_rep_sketches(&mut self, sketches: &[ViewRepSketch]) {
        self.writer.write_bit_long(sketches.len() as i32);
        for sketch in sketches {
            self.writer.write_bit_long(sketch.id);
            self.writer.write_bit_long(sketch.version);
            self.writer.write_bit_long(sketch.references.len() as i32);
            for reference in &sketch.references {
                self.write_view_rep_handle(DwgReferenceType::SoftPointer, reference.object);
                self.writer.write_bit(reference.flag);
            }
            self.writer.write_bit_long(sketch.reserved);
            self.writer.write_bit(sketch.enabled);
            self.write_view_rep_geometry(&sketch.geometry);
            self.writer.write_bit(sketch.final_flag);
        }
    }

    fn write_view_rep(&mut self, value: &ViewRep) {
        for item in value.header_values {
            self.writer.write_bit_long(item);
        }
        self.writer.write_variable_text(&value.name);
        self.writer.write_bit_long(value.scale);
        self.writer.write_bit_long(value.header_status);
        self.writer.write_variable_text(&value.description);
        self.writer.write_bit_long_long(value.source_id);
        self.writer.write_bit(value.source_enabled);
        self.writer.write_bit_long(value.model_count());
        self.write_view_rep_model(&ViewRepModelGeometry {
            model_id: value.model_id,
            guid: value.guid.clone(),
            marker: value.marker,
            transform: value.transform,
            transform_version: value.transform_version,
            database_id: value.database_id,
            geometry_version: value.geometry_version,
            geometry_marker: value.geometry_marker,
            sketches: Vec::new(),
        });
        self.write_view_rep_sketches(&value.sketches);
        for model in &value.more_models {
            self.write_view_rep_model(model);
            self.write_view_rep_sketches(&model.sketches);
        }
        for handle in value.related_objects {
            self.write_view_rep_handle(DwgReferenceType::SoftPointer, handle);
        }
        self.write_view_rep_handle(DwgReferenceType::HardPointer, value.source_manager);
        for handle in value.owned_objects {
            self.write_view_rep_handle(DwgReferenceType::HardOwnership, handle);
        }
        for handle in value.optional_objects {
            self.write_view_rep_handle(DwgReferenceType::SoftPointer, handle);
        }
        self.writer.write_2raw_double(value.position);
        self.writer.write_bit_double(value.rotation);
        self.write_view_rep_handle(DwgReferenceType::HardPointer, value.orientation);
        self.writer.write_bit(value.is_active);
        self.writer.write_bit_short(value.projection);
        for handle in value.linked_views {
            self.write_view_rep_handle(DwgReferenceType::SoftPointer, handle);
        }
        self.writer
            .write_bit_long(value.section_sketches.len() as i32);
        for path in &value.section_sketches {
            self.writer.write_variable_text(&path.class_name);
            self.writer
                .write_bit_short(path.objects.len().saturating_sub(1) as i16);
            for handle in &path.objects {
                self.write_view_rep_handle(DwgReferenceType::SoftPointer, *handle);
            }
        }
        self.writer.write_bit_long(value.action_mode);
        if let Some(action) = value.action {
            self.write_view_rep_handle(DwgReferenceType::HardOwnership, action);
        }
        self.writer.write_bit(value.has_parent);
        self.write_view_rep_handle(DwgReferenceType::SoftPointer, value.parent);
        self.writer.write_bit_long(value.tail_version);
        self.writer.write_bit_long(value.tail_state);
        self.writer.write_bit_long_long(value.tail_id);
        self.writer.write_bit_long(value.path_count);
        self.writer.write_bit_long(value.path_version);
        self.writer.write_bit_long_long(value.path_id);
        self.writer.write_bit(value.has_block_path);
        if let Some(path) = &value.block_path {
            self.writer.write_variable_text(&path.class_name);
            self.writer.write_bit_long(path.version);
            self.writer.write_bit_long(path.entries.len() as i32);
            for entry in &path.entries {
                self.writer.write_byte(entry.flag);
                self.writer.write_byte(entry.kind);
                self.write_view_rep_handle(DwgReferenceType::SoftPointer, entry.object);
            }
        }
        self.write_view_rep_handle(DwgReferenceType::HardPointer, value.style);
    }

    fn write_class_object_data(&mut self, data: &ClassObjectData) {
        match data {
            ClassObjectData::ObjectDataDictionary(value) => {
                // Map sorts the entries by key: *A1, *A10, ..., *A2.
                let mut entries: Vec<_> = value
                    .entries
                    .iter()
                    .filter(|(_, handle)| self.is_writable_object(handle))
                    .collect();
                entries.sort_by(|a, b| a.0.cmp(&b.0));
                self.writer.write_bit_long(entries.len() as i32);
                self.writer.write_bit_short(value.duplicate_cloning);
                self.writer.write_byte(value.hard_owner as u8);
                for (name, handle) in entries {
                    self.writer.write_variable_text(name);
                    self.writer
                        .write_handle(DwgReferenceType::SoftOwnership, handle.value());
                }
                self.writer.write_bit_double(0.0);
            }
            ClassObjectData::ObjectDataDescriptor(value) => {
                self.write_object_data_payload(false, &value.payload);
                self.writer.write_bit_long(value.kind);
                self.writer.write_variable_text(&value.name);
                self.writer.write_bit_long(0);
            }
            ClassObjectData::ObjectDataRecord(value) => {
                self.write_object_data_payload(true, &value.payload);
                self.writer
                    .write_handle(DwgReferenceType::SoftPointer, value.table.value());
            }
            ClassObjectData::Empty => {}
            ClassObjectData::ViewRepModelSpaceSource(value) => {
                self.writer.write_bit(value.enabled);
                for item in value.header_values {
                    self.writer.write_bit_long(item);
                }
                for item in value.transform {
                    self.writer.write_bit_double(item);
                }
                self.writer.write_bit_long(value.source_version);
                self.writer.write_bit_long(value.source_status);
                self.writer
                    .write_main_handle(DwgReferenceType::Undefined, value.model.value());
                self.writer.write_bit_long(value.guid.data1);
                self.writer.write_bit_short(value.guid.data2);
                self.writer.write_bit_short(value.guid.data3);
                for item in value.guid.data4 {
                    self.writer.write_byte(item);
                }
                for handle in value.references {
                    self.write_view_rep_handle(DwgReferenceType::SoftPointer, handle);
                }
                for item in value.tail_values {
                    self.writer.write_bit_long(item);
                }
                self.write_view_rep_handle(DwgReferenceType::SoftOwnership, value.orientation);
            }
            ClassObjectData::ViewRep(value) => self.write_view_rep(value),
            ClassObjectData::ViewRepSourceManager(value) => {
                self.writer.write_bit(value.has_source);
                if value.has_source {
                    self.writer
                        .write_handle(DwgReferenceType::SoftOwnership, value.source.value());
                }
                self.writer.write_bit_long(value.status);
            }
            ClassObjectData::ViewRepStandard(value) => {
                for &item in &value.values[..ViewRepStandard::stored_len(self.dxf_version)] {
                    self.writer.write_bit_long(item);
                }
            }
            ClassObjectData::ViewRepOrientationDefinition => {}
            ClassObjectData::ViewRepOrientation(value) => {
                self.writer.write_3bit_double(value.camera);
                self.writer.write_3bit_double(value.target);
                self.writer.write_3bit_double(value.normal);
            }
            ClassObjectData::ViewRepSectionDefinition(value) => {
                self.writer.write_bit_long(value.version);
                self.writer.write_bit_double(value.section_depth);
                self.writer.write_bit_long(value.flags[0]);
                self.writer.write_bit_long(value.flags[1]);
            }
            ClassObjectData::ViewRepModelSpaceViewSelectionSet(value) => {
                self.writer.write_bit_long(value.version);
                self.writer.write_bit_long(value.entities.len() as i32);
                for handle in &value.entities {
                    self.writer
                        .write_handle(DwgReferenceType::SoftPointer, handle.value());
                }
            }
            ClassObjectData::SpatialIndex(value) => {
                self.writer.write_bit_long(value.last_updated_julian_day);
                self.writer.write_bit_long(value.last_updated_milliseconds);
                for component in [
                    value.min_corner.x,
                    value.min_corner.y,
                    value.min_corner.z,
                    value.max_corner.x,
                    value.max_corner.y,
                    value.max_corner.z,
                ] {
                    self.writer.write_bit_double(component);
                }
                self.writer
                    .write_bit_long(value.indexed_objects.len() as i32);
                for handle in &value.indexed_objects {
                    self.writer
                        .write_main_handle(DwgReferenceType::HardPointer, handle.value());
                }
                // The undocumented trailing block is only ACAD's derived
                // acceleration cache. A zero-length cache is canonical and
                // lets the host rebuild it from the semantic object list.
                self.writer.write_bit_long(0);
            }
            ClassObjectData::VisualLispData(value) => {
                let text = self.writer.encode_legacy_text(&value.text);
                self.writer.write_bit_long(value.flags);
                self.writer.write_bit_long(text.len() as i32);
                self.writer.write_bit_long(value.values.len() as i32);
                for value in &value.values {
                    match value {
                        VisualLispValue::Object(handle) => {
                            self.writer.write_byte(1);
                            self.writer
                                .write_handle(DwgReferenceType::HardPointer, handle.value());
                        }
                        VisualLispValue::Real(real) => {
                            self.writer.write_byte(2);
                            self.writer.write_bit_double(*real);
                        }
                    }
                }
                self.writer.write_bytes(&text);
            }
            ClassObjectData::LayerFilter(value) => {
                self.writer.write_bit_long(value.names.len() as i32);
                for name in &value.names {
                    self.writer.write_variable_text(name);
                }
            }
            ClassObjectData::PartialViewingIndex(value) => {
                self.writer.write_bit_long(value.entries.len() as i32);
                if !value.entries.is_empty() {
                    self.writer.write_bit(value.has_entries);
                }
                for entry in &value.entries {
                    self.writer.write_3bit_double(entry.extents_min);
                    self.writer.write_3bit_double(entry.extents_max);
                    self.writer
                        .write_handle(DwgReferenceType::HardPointer, entry.object.value());
                }
            }
            ClassObjectData::VbaProject(value) => {
                let data = value.storage.encode();
                self.writer.write_bit_long(data.len() as i32);
                // From R2004 on the bytes are in the AcDb:VBAProject section.
                if !self.version.r2004_plus() {
                    self.writer.write_bytes(&data);
                }
            }
            ClassObjectData::SectionManager(value) => {
                self.writer.write_bit(value.is_live);
                self.writer.write_bit_short(value.sections.len() as i16);
                for section in &value.sections {
                    self.writer
                        .write_handle(DwgReferenceType::HardPointer, section.value());
                }
            }
            ClassObjectData::SectionSettings(value) => {
                self.writer.write_bit_long(value.current_type);
                self.writer.write_bit_long(value.types.len() as i32);
                for section_type in &value.types {
                    self.writer.write_bit_long(section_type.section_type);
                    self.writer.write_bit_long(section_type.generation);
                    self.writer
                        .write_bit_long(section_type.sources.len() as i32);
                    for source in &section_type.sources {
                        self.writer
                            .write_handle(DwgReferenceType::HardPointer, source.value());
                    }
                    self.writer.write_handle(
                        DwgReferenceType::SoftPointer,
                        section_type.destination_block.value(),
                    );
                    self.writer
                        .write_variable_text(&section_type.destination_file);
                    self.writer
                        .write_bit_long(section_type.geometry.len() as i32);
                    for geometry in &section_type.geometry {
                        self.writer.write_bit_long(geometry.geometry_count);
                        self.writer.write_bit_long(geometry.index);
                        self.writer.write_bit_long(geometry.flags);
                        self.writer.write_cm_color(&geometry.color);
                        self.writer.write_variable_text(&geometry.layer);
                        self.writer.write_variable_text(&geometry.linetype);
                        self.writer.write_bit_double(geometry.linetype_scale);
                        self.writer.write_variable_text(&geometry.plot_style);
                        if self.version.r2000_plus() {
                            self.writer.write_bit_long(geometry.lineweight);
                        }
                        self.writer.write_bit_short(geometry.face_transparency);
                        self.writer.write_bit_short(geometry.edge_transparency);
                        self.writer.write_bit_short(geometry.hatch_type);
                        self.writer.write_variable_text(&geometry.hatch_pattern);
                        self.writer.write_bit_double(geometry.hatch_angle);
                        self.writer.write_bit_double(geometry.hatch_spacing);
                        self.writer.write_bit_double(geometry.hatch_scale);
                    }
                }
            }
            ClassObjectData::LightList(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit_long(value.lights.len() as i32);
                for light in &value.lights {
                    self.writer
                        .write_handle(DwgReferenceType::HardPointer, light.handle.value());
                    self.writer.write_variable_text(&light.name);
                }
            }
            ClassObjectData::Sun(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit(value.is_on);
                self.writer.write_cm_color(&value.color);
                self.writer.write_bit_double(value.intensity);
                self.writer.write_bit(value.has_shadow);
                self.writer.write_bit_long(value.julian_day);
                self.writer.write_bit_long(value.milliseconds);
                self.writer.write_bit(value.is_daylight_savings_on);
                self.writer.write_bit_long(value.shadow_type);
                self.writer.write_bit_short(value.shadow_map_size);
                self.writer.write_byte(value.shadow_softness);
            }
            ClassObjectData::RenderSettings(value) => {
                let predefined = self.version.r2013_plus(self.dxf_version);
                self.write_render_settings_data(value, predefined);
            }
            ClassObjectData::MentalRayRenderSettings(value) => {
                self.write_render_settings_data(&value.base, false);
                self.writer.write_bit_long(value.version);
                self.writer.write_bit_long(value.sampling_min);
                self.writer.write_bit_long(value.sampling_max);
                self.writer.write_bit_short(value.sampling_filter);
                self.writer.write_bit_double(value.sampling_filter_width);
                self.writer.write_bit_double(value.sampling_filter_height);
                for component in value.sampling_contrast {
                    self.writer.write_bit_double(component);
                }
                self.writer.write_bit_short(value.shadow_mode);
                self.writer.write_bit(value.shadow_maps_enabled);
                self.writer.write_bit(value.ray_tracing_enabled);
                for depth in value.ray_trace_depth {
                    self.writer.write_bit_long(depth);
                }
                self.writer.write_bit(value.global_illumination_enabled);
                self.writer
                    .write_bit_long(value.global_illumination_sample_count);
                self.writer
                    .write_bit(value.global_illumination_sample_radius_enabled);
                self.writer
                    .write_bit_double(value.global_illumination_sample_radius);
                self.writer.write_bit_long(value.photons_per_light);
                for depth in value.photon_trace_depth {
                    self.writer.write_bit_long(depth);
                }
                self.writer.write_bit(value.final_gathering_enabled);
                self.writer.write_bit_long(value.final_gathering_ray_count);
                for state in value.final_gathering_sample_radius_state {
                    self.writer.write_bit(state);
                }
                for radius in value.final_gathering_sample_radius {
                    self.writer.write_bit_double(radius);
                }
                self.writer.write_bit_double(value.light_luminance_scale);
                self.writer.write_bit_short(value.diagnostics_mode);
                self.writer.write_bit_short(value.diagnostics_grid_mode);
                self.writer.write_bit_double(value.diagnostics_grid_size);
                self.writer.write_bit_short(value.diagnostics_photon_mode);
                self.writer.write_bit_short(value.diagnostics_bsp_mode);
                self.writer.write_bit(value.export_mi_enabled);
                self.writer.write_variable_text(&value.description);
                self.writer.write_bit_long(value.tile_size);
                self.writer.write_bit_short(value.tile_order);
                self.writer.write_bit_long(value.memory_limit);
                self.writer.write_bit(value.diagnostics_samples_mode);
                self.writer.write_bit_double(value.energy_multiplier);
            }
            ClassObjectData::RapidRtRenderSettings(value) => {
                self.write_render_settings_data(&value.base, false);
                self.writer.write_bit_long(value.version);
                self.writer.write_bit_long(value.render_target);
                self.writer.write_bit_long(value.render_level);
                self.writer.write_bit_long(value.render_time);
                self.writer.write_bit_long(value.lighting_model);
                self.writer.write_bit_long(value.filter_type);
                self.writer.write_bit_double(value.filter_width);
                self.writer.write_bit_double(value.filter_height);
                self.writer.write_bit(value.base.has_predefined);
            }
            ClassObjectData::GradientBackground(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit_long(value.color_top as i32);
                self.writer.write_bit_long(value.color_middle as i32);
                self.writer.write_bit_long(value.color_bottom as i32);
                self.writer.write_bit_double(value.horizon);
                self.writer.write_bit_double(value.height);
                self.writer.write_bit_double(value.rotation);
            }
            ClassObjectData::GroundPlaneBackground(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit_long(value.color_sky_zenith as i32);
                self.writer.write_bit_long(value.color_sky_horizon as i32);
                self.writer
                    .write_bit_long(value.color_underground_horizon as i32);
                self.writer
                    .write_bit_long(value.color_underground_azimuth as i32);
                self.writer.write_bit_long(value.color_near as i32);
                self.writer.write_bit_long(value.color_far as i32);
            }
            ClassObjectData::IblBackground(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit(value.enabled);
                self.writer.write_variable_text(&value.name);
                self.writer.write_bit_double(value.rotation);
                self.writer.write_bit(value.display_image);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.secondary_background.value(),
                );
            }
            ClassObjectData::ImageBackground(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_variable_text(&value.filename);
                self.writer.write_bit(value.fit_to_screen);
                self.writer.write_bit(value.maintain_aspect_ratio);
                self.writer.write_bit(value.use_tiling);
                self.writer.write_2bit_double(value.offset);
                self.writer.write_2bit_double(value.scale);
            }
            ClassObjectData::SkyLightBackground(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.sun.value());
            }
            ClassObjectData::SolidBackground(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit_long(value.color as i32);
            }
            ClassObjectData::RenderEntry(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_variable_text(&value.image_filename);
                self.writer.write_variable_text(&value.preset_name);
                self.writer.write_variable_text(&value.view_name);
                self.writer.write_bit_long(value.width);
                self.writer.write_bit_long(value.height);
                self.writer.write_bit_short(value.start_year);
                self.writer.write_bit_short(value.start_month);
                self.writer.write_bit_short(value.start_day);
                self.writer.write_bit_short(value.start_hour);
                self.writer.write_bit_short(value.start_minute);
                self.writer.write_bit_short(value.start_second);
                self.writer.write_bit_short(value.start_millisecond);
                self.writer.write_bit_short(value.end_year);
                self.writer.write_bit_short(value.end_month);
                self.writer.write_bit_short(value.end_day);
                self.writer.write_bit_short(value.end_hour);
                self.writer.write_bit_short(value.end_minute);
                self.writer.write_bit_short(value.end_second);
                self.writer.write_bit_short(value.end_millisecond);
                self.writer.write_bit_double(value.render_time);
                self.writer.write_bit_long(value.memory_amount);
                self.writer.write_bit_long(value.material_count);
                self.writer.write_bit_long(value.light_count);
                self.writer.write_bit_long(value.triangle_count);
                self.writer.write_bit_long(value.display_index);
            }
            ClassObjectData::RenderEnvironment(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit(value.fog_enabled);
                self.writer.write_bit(value.fog_background_enabled);
                for component in value.fog_color {
                    self.writer.write_byte(component);
                }
                self.writer.write_bit_double(value.fog_density_near);
                self.writer.write_bit_double(value.fog_density_far);
                self.writer.write_bit_double(value.fog_distance_near);
                self.writer.write_bit_double(value.fog_distance_far);
                self.writer.write_bit(value.environment_image_enabled);
                self.writer
                    .write_variable_text(&value.environment_image_filename);
            }
            ClassObjectData::RenderGlobal(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit_long(value.procedure);
                self.writer.write_bit_long(value.destination);
                self.writer.write_bit(value.save_enabled);
                self.writer.write_variable_text(&value.save_filename);
                self.writer.write_bit_long(value.image_width);
                self.writer.write_bit_long(value.image_height);
                self.writer.write_bit(value.predefined_presets_first);
                self.writer.write_bit(value.high_level_info);
            }
            ClassObjectData::MotionPath(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.camera_path.value());
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.target_path.value());
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.view.value());
                self.writer.write_bit_short(value.frames);
                self.writer.write_bit_short(value.frame_rate);
                self.writer.write_bit(value.corner_deceleration);
            }
            ClassObjectData::CurvePath(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.entity.value());
            }
            ClassObjectData::PointPath(value) => {
                self.writer.write_bit_short(value.class_version);
                self.writer.write_3bit_double(value.point);
            }
            ClassObjectData::TvDeviceProperties(value) => {
                self.writer.write_bit_long(value.flags as i32);
                self.writer.write_bit_short(value.max_regen_threads);
                self.writer.write_bit_long(value.use_lut_palette);
                self.writer.write_bit_long_long(value.alternate_highlight);
                self.writer
                    .write_bit_long_long(value.alternate_highlight_color);
                self.writer.write_bit_long_long(value.geometry_shader_usage);
                self.writer.write_bit_long(value.blending_mode);
                self.writer.write_bit_double(value.antialiasing_level);
                self.writer.write_bit_double(value.reserved_double);
            }
            ClassObjectData::PointCloudDefinition(value)
            | ClassObjectData::PointCloudDefinitionEx(value) => {
                self.write_point_cloud_definition(value);
            }
            ClassObjectData::PointCloudDefinitionReactor(value)
            | ClassObjectData::PointCloudDefinitionReactorEx(value) => {
                self.writer.write_bit_long(value.class_version);
            }
            ClassObjectData::PointCloudColorMap(value) => {
                self.writer.write_bit_short(value.class_version);
                self.writer
                    .write_variable_text(&value.default_intensity_scheme);
                self.writer
                    .write_variable_text(&value.default_elevation_scheme);
                self.writer
                    .write_variable_text(&value.default_classification_scheme);
                self.write_point_cloud_ramps(&value.color_ramps);
                self.write_point_cloud_ramps(&value.classification_color_ramps);
            }
            ClassObjectData::NavisworksModelDefinition(value) => {
                self.writer.write_bit_short(value.flags);
                self.writer.write_variable_text(&value.path);
                self.writer.write_bit(value.status);
                self.writer.write_3bit_double(value.extents_min);
                self.writer.write_3bit_double(value.extents_max);
                self.writer.write_bit(value.host_drawing_visibility);
            }
            ClassObjectData::ContextDataManager(value) => {
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.object_context.value());
                self.writer.write_bit_long(value.sub_managers.len() as i32);
                for manager in &value.sub_managers {
                    self.writer
                        .write_handle(DwgReferenceType::HardPointer, manager.handle.value());
                    self.writer.write_bit_long(manager.entries.len() as i32);
                    for entry in &manager.entries {
                        self.writer
                            .write_handle(DwgReferenceType::SoftOwnership, entry.item.value());
                        self.writer.write_variable_text(&entry.name);
                    }
                }
            }
            ClassObjectData::SunStudy(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_variable_text(&value.setup_name);
                self.writer.write_variable_text(&value.description);
                self.writer.write_bit_long(value.output_type);
                if value.output_type == 0 {
                    self.writer.write_bit(value.use_subset);
                    self.writer.write_variable_text(&value.sheet_set_name);
                    self.writer.write_variable_text(&value.sheet_subset_name);
                }
                self.writer.write_bit(value.select_dates_from_calendar);
                self.writer.write_bit_long(value.dates.len() as i32);
                for date in &value.dates {
                    self.writer.write_bit_long(date.julian_day);
                    self.writer.write_bit_long(date.milliseconds);
                }
                self.writer.write_bit(value.select_range_of_dates);
                if value.select_range_of_dates {
                    self.writer.write_bit_long(value.start_time);
                    self.writer.write_bit_long(value.end_time);
                    self.writer.write_bit_long(value.interval);
                }
                self.writer.write_bit_long(value.hours.len() as i32);
                for hour in &value.hours {
                    self.writer.write_bit(*hour);
                }
                self.writer.write_bit_long(value.shade_plot_type);
                self.writer.write_bit_long(value.viewport_count);
                self.writer.write_bit_long(value.rows);
                self.writer.write_bit_long(value.columns);
                self.writer.write_bit_double(value.spacing);
                self.writer.write_bit(value.lock_viewports);
                self.writer.write_bit(value.label_viewports);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.page_setup_wizard.value(),
                );
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.view.value());
                self.writer
                    .write_handle(DwgReferenceType::SoftOwnership, value.visual_style.value());
                self.writer
                    .write_handle(DwgReferenceType::SoftOwnership, value.text_style.value());
            }
            ClassObjectData::DataTable(value) => {
                self.writer.write_bit_short(value.flags);
                self.writer.write_bit_long(value.columns.len() as i32);
                self.writer.write_bit_long(value.row_count);
                self.writer.write_variable_text(&value.name);
                for column in &value.columns {
                    self.writer.write_bit_long(column.value_type);
                    self.writer.write_variable_text(&column.name);
                    let cell_type = column
                        .cell_type()
                        .expect("DATATABLE validated by object writer");
                    for row in &column.rows {
                        match cell_type {
                            DataTableCellType::Integer => self.writer.write_bit_long(row.integer),
                            DataTableCellType::Double => self.writer.write_bit_double(row.real),
                            DataTableCellType::Text => self.writer.write_variable_text(&row.text),
                            DataTableCellType::Point => self.writer.write_3bit_double(row.point),
                            DataTableCellType::ObjectId | DataTableCellType::SoftPointerId => self
                                .writer
                                .write_handle(DwgReferenceType::SoftPointer, row.handle.value()),
                            DataTableCellType::HardOwnerId => self
                                .writer
                                .write_handle(DwgReferenceType::HardOwnership, row.handle.value()),
                            DataTableCellType::SoftOwnerId => self
                                .writer
                                .write_handle(DwgReferenceType::SoftOwnership, row.handle.value()),
                            DataTableCellType::HardPointerId => self
                                .writer
                                .write_handle(DwgReferenceType::HardPointer, row.handle.value()),
                            #[expect(clippy::unreachable, reason = "the object writer validated the DATATABLE cell types")]
                            _ => unreachable!("DATATABLE validated by object writer"),
                        }
                    }
                }
            }
            ClassObjectData::DataLink(value) => {
                self.writer.write_variable_text(&value.data_adapter);
                self.writer.write_variable_text(&value.description);
                self.writer.write_variable_text(&value.tooltip);
                self.writer.write_variable_text(&value.connection_string);
                // Bit 8 of the DWG option says the data map follows, and AutoCAD refuses a link
                // whose bit and map disagree.
                let has_data_map = !value.data_map.is_empty();
                let option = if has_data_map {
                    value.option | DataLink::HAS_DATA_MAP
                } else {
                    value.option & !DataLink::HAS_DATA_MAP
                };
                self.writer.write_bit_long(option);
                self.writer.write_bit_long(value.update_option);
                self.writer.write_bit_long(value.flags);
                self.writer.write_bit_short(value.year);
                self.writer.write_bit_short(value.month);
                self.writer.write_bit_short(value.day);
                self.writer.write_bit_short(value.hour);
                self.writer.write_bit_short(value.minute);
                self.writer.write_bit_short(value.second);
                self.writer.write_bit_short(value.millisecond);
                self.writer.write_bit_short(value.path_option);
                self.writer.write_bit_long(value.status_flags);
                self.writer.write_variable_text(&value.update_status);
                self.writer.write_bit_long(value.custom_data.len() as i32);
                // The connected objects (the tables the link feeds) are
                // pointers: they belong to their own block records.
                for item in &value.custom_data {
                    self.writer
                        .write_handle(DwgReferenceType::SoftPointer, item.target.value());
                }
                if has_data_map {
                    self.writer.write_bit_long(value.data_map.len() as i32);
                    for item in &value.data_map {
                        self.write_table_custom_data(item);
                    }
                }
                self.writer
                    .write_handle(DwgReferenceType::HardOwnership, value.hard_owner.value());
            }
            ClassObjectData::PersistentSubentityManager(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_bit_long(value.reserved_zero);
                self.writer.write_bit_long(value.reserved_two);
                self.writer.write_bit_long(value.associated_step_count);
                self.writer.write_bit_long(value.associated_subentity_count);
                self.writer.write_bit_long(value.steps.len() as i32);
                for step in &value.steps {
                    self.writer.write_bit_long(*step);
                }
                self.writer.write_bit_long(value.subentities.len() as i32);
                for subentity in &value.subentities {
                    self.writer.write_bit_long(*subentity);
                }
            }
            ClassObjectData::GeoMapImage(value) => {
                self.writer.write_bit_long(value.class_version);
                self.writer.write_raw_double(value.origin.x);
                self.writer.write_raw_double(value.origin.y);
                self.writer.write_raw_double(value.origin.z);
                self.writer.write_2raw_double(value.image_size);
                self.writer.write_bit_short(value.display_properties);
                self.writer.write_bit(value.clipping_enabled);
                self.writer.write_byte(value.brightness);
                self.writer.write_byte(value.contrast);
                self.writer.write_byte(value.fade);
            }
            ClassObjectData::DetailViewStyle(value) => {
                self.writer.write_bit_short(value.base.class_version);
                self.writer.write_variable_text(&value.base.description);
                self.writer.write_bit(value.base.modified_for_recompute);
                if self.version.r2018_plus(self.dxf_version) {
                    self.writer
                        .write_variable_text(value.base.display_name_or_description());
                    self.writer.write_bit_long(value.base.flags);
                }
                self.writer.write_bit_short(value.class_version);
                self.writer.write_bit_long(value.flags);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.identifier_style.value(),
                );
                self.writer.write_cm_color(&value.identifier_color);
                self.writer.write_bit_double(value.identifier_height);
                self.writer
                    .write_variable_text(&value.identifier_excluded_characters);
                self.writer.write_bit_double(value.identifier_offset);
                self.writer.write_byte(value.identifier_placement);
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.arrow_symbol.value());
                self.writer.write_cm_color(&value.arrow_symbol_color);
                self.writer.write_bit_double(value.arrow_symbol_size);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.boundary_linetype.value(),
                );
                self.writer.write_bit_long(value.boundary_lineweight);
                self.writer.write_cm_color(&value.boundary_color);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.view_label_text_style.value(),
                );
                self.writer.write_cm_color(&value.view_label_text_color);
                self.writer.write_bit_double(value.view_label_text_height);
                self.writer.write_bit_long(value.view_label_attachment);
                self.writer.write_bit_double(value.view_label_offset);
                self.writer.write_bit_long(value.view_label_alignment);
                self.writer.write_variable_text(&value.view_label_pattern);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.connection_linetype.value(),
                );
                self.writer.write_bit_long(value.connection_lineweight);
                self.writer.write_cm_color(&value.connection_color);
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.border_linetype.value());
                self.writer.write_bit_long(value.border_lineweight);
                self.writer.write_cm_color(&value.border_color);
                self.writer.write_byte(value.model_edge);
            }
            ClassObjectData::SectionViewStyle(value) => {
                self.writer.write_bit_short(value.base.class_version);
                self.writer.write_variable_text(&value.base.description);
                self.writer.write_bit(value.base.modified_for_recompute);
                if self.version.r2018_plus(self.dxf_version) {
                    self.writer
                        .write_variable_text(value.base.display_name_or_description());
                    self.writer.write_bit_long(value.base.flags);
                }
                self.writer.write_bit_short(value.class_version);
                self.writer.write_bit_long(value.flags);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.identifier_style.value(),
                );
                self.writer.write_cm_color(&value.identifier_color);
                self.writer.write_bit_double(value.identifier_height);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.arrow_start_symbol.value(),
                );
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.arrow_end_symbol.value(),
                );
                self.writer.write_cm_color(&value.arrow_symbol_color);
                self.writer.write_bit_double(value.arrow_symbol_size);
                self.writer
                    .write_variable_text(&value.identifier_excluded_characters);
                self.writer
                    .write_bit_double(value.arrow_symbol_extension_length);
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.plane_linetype.value());
                self.writer.write_bit_long(value.plane_lineweight);
                self.writer.write_cm_color(&value.plane_color);
                self.writer
                    .write_handle(DwgReferenceType::HardPointer, value.bend_linetype.value());
                self.writer.write_bit_long(value.bend_lineweight);
                self.writer.write_cm_color(&value.bend_color);
                self.writer.write_bit_double(value.bend_line_length);
                self.writer.write_bit_double(value.end_line_length);
                self.writer.write_handle(
                    DwgReferenceType::HardPointer,
                    value.view_label_text_style.value(),
                );
                self.writer.write_cm_color(&value.view_label_text_color);
                self.writer.write_bit_double(value.view_label_text_height);
                self.writer.write_bit_long(value.view_label_attachment);
                self.writer.write_bit_double(value.view_label_offset);
                self.writer.write_bit_long(value.view_label_alignment);
                self.writer.write_variable_text(&value.view_label_pattern);
                self.writer.write_cm_color(&value.hatch_color);
                self.writer.write_cm_color(&value.hatch_background_color);
                self.writer.write_variable_text(&value.hatch_pattern);
                self.writer.write_bit_double(value.hatch_scale);
                self.writer.write_bit_long(value.hatch_transparency);
                self.writer.write_bit(value.reserved_flags[0]);
                self.writer.write_bit(value.reserved_flags[1]);
                self.writer.write_bit_long(value.identifier_position);
                self.writer.write_bit_double(value.identifier_offset);
                self.writer.write_bit_long(value.arrow_position);
                self.writer.write_bit_double(value.end_line_overshoot);
                self.writer.write_bit_long(value.hatch_angles.len() as i32);
                for angle in &value.hatch_angles {
                    self.writer.write_bit_double(*angle);
                }
            }
            ClassObjectData::AcMeCommandHistory(value) => {
                self.writer.write_bit_short(value.class_version);
            }
            ClassObjectData::AcMeScope(value) => {
                for number in value.release {
                    self.writer.write_byte(number);
                }
                self.writer.write_bit_short(value.class_version);
                self.writer.write_byte(value.kind);
                for _ in 0..72 {
                    self.writer.write_bit(false);
                }
                let count = value.objects.len() as i32;
                for number in [count, value.capacity.max(count), 0] {
                    self.writer.write_bit_long(number);
                }
                for object in &value.objects {
                    self.writer.write_byte(0);
                    self.writer.write_handle(DwgReferenceType::HardOwnership, object.value());
                }
                for at in 0..13 {
                    self.writer.write_bit_long(if at == 6 { value.state } else { 0 });
                }
            }
            ClassObjectData::AcMeStateManager(value) => {
                self.writer.write_bit_short(value.class_version);
            }
            ClassObjectData::CsacDocumentOptions(value) => {
                self.writer.write_bit_short(value.class_version);
            }
        }
    }
}

/// Map 3D Object Data as Civil 3D 2027 saves it to DWG: a drawing's type
/// dictionary and its five built-in types, which every drawing with Object
/// Data holds the same.
#[cfg(test)]
mod object_data_tests {
    use super::*;
    use crate::classes::DxfClass;
    use crate::document::CadDocument;
    use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
    use crate::io::dwg::dwg_version::DwgVersion;
    use crate::objects::object_data::built_in_descriptors;
    use crate::types::{DxfVersion, Handle};

    const CIVIL3D: [(u64, u64, &str); 6] = [
        // IRD_DSC_DICT, handle 139
        (139, 10, concat!(
            "410062E40643D01009032A0041003100410A8010400C400C001042A00410031003100410A8010400C400C801042A0041",
            "0031003300410A8010400C400D001042A0041003100350040CA8010400C801032A004100330040CA8010400D001032A0",
            "04100350040CA8010400D801032A004100370040CA8010400E001032A0041003900C603A085208510C610CA90CB10CB9",
            "0CC10CC90CD10C690C710C790C810C890C910C990CA7",
        )),
        // IRD_DSC_RECORD, handle 140
        (140, 139, concat!(
            "41406324060100A9720115000043006C0061007300730000004900720064000000000049007200640000005400680065",
            "002000620061007300650020007300750070006500720063006C006100730073000000490072006400200043006C0061",
            "007300730020005600200031002E003000320000000000000000454000242D0C01B0018401CC01CC00B4017C00B40124",
            "01C8019002E803008317",
        )),
        // IRD_DSC_RECORD, handle 141
        (141, 139, concat!(
            "41406364060100A9A20117000043006C006100730073004E0075006D0065007200690063000000490072006400000043",
            "006C006100730073000000490072006400000054006800650020006200610073006500200063006C0061007300730020",
            "0066006F007200200074006800650020006E0075006D00650072006900630073000000490072006400200043006C0061",
            "007300730020005600200031002E00300032000000000000000045C00024490C01B0018401CC01CC013801D401B40194",
            "01C801A4018C00B4017C00B4012401C8019000A80782048317",
        )),
        // IRD_DSC_RECORD, handle 142
        (142, 139, concat!(
            "414063A4060100A9880116000043006C006100730073005200650061006C000000490072006400000043006C00610073",
            "0073004E0075006D0065007200690063000000490072006400000054006800650020007200650061006C002000760061",
            "006C00750065000000490072006400200043006C0061007300730020005600200031002E003000320000000000000000",
            "458000243D0C01B0018401CC01CC01480194018401B000B4017C00B4012401C8019003E80382068317",
        )),
        // IRD_DSC_RECORD, handle 143
        (143, 139, concat!(
            "414063E4060100A9880116000043006C006100730073004C006F006E0067000000490072006400000043006C00610073",
            "0073004E0075006D0065007200690063000000490072006400000054006800650020006C006F006E0067002000760061",
            "006C00750065000000490072006400200043006C0061007300730020005600200031002E003000320000000000000000",
            "458000243D0C01B0018401CC01CC013001BC01B8019C00B4017C00B4012401C8019003E80382088317",
        )),
        // IRD_DSC_RECORD, handle 144
        (144, 139, concat!(
            "41406424060100A9840116000043006C0061007300730043006800610072000000490072006400000043006C00610073",
            "0073000000490072006400000054006800650020006300680061007200610063007400650072002000760061006C0075",
            "0065000000490072006400200043006C0061007300730020005600200031002E00300032000000000000000045800024",
            "3D0C01B0018401CC01CC010C01A0018401C800B4017C00B4012401C8019003E803820A8317",
        )),
    ];

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    fn objects() -> Vec<ClassObject> {
        let dictionary = Handle::new(CIVIL3D[0].0);
        let entries = (1..=15)
            .map(|i| (format!("*A{i}"), Handle::new(dictionary.value() + i)))
            .collect();
        let object = |handle: u64, owner: u64, data| ClassObject {
            handle: Handle::new(handle),
            owner: Handle::new(owner),
            reactors: vec![Handle::new(owner)],
            xdictionary_handle: None,
            data,
        };
        let mut objects = vec![object(
            CIVIL3D[0].0,
            CIVIL3D[0].1,
            ClassObjectData::ObjectDataDictionary(ObjectDataDictionary {
                entries,
                ..ObjectDataDictionary::default()
            }),
        )];
        for ((handle, owner, _), descriptor) in CIVIL3D[1..].iter().zip(built_in_descriptors()) {
            objects.push(object(
                *handle,
                *owner,
                ClassObjectData::ObjectDataDescriptor(descriptor),
            ));
        }
        objects
    }

    #[test]
    fn object_data_matches_civil3d() {
        let mut document = CadDocument::with_version(DxfVersion::AC1032);
        for (number, (name, cpp)) in [
            ("IRD_DSC_DICT", "CIrdDscDict"),
            ("IRD_DSC_RECORD", "CIrdDscRecord"),
            ("IRD_OBJ_RECORD", "CIrdObjRecord"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut class = DxfClass::new(name, cpp);
            class.class_number = 500 + number as i16;
            document.classes.push_preserving(class);
        }
        let objects = objects();
        // The dictionary's other ten entries are tables, which only need to exist.
        for handle in CIVIL3D[0].0 + 6..=CIVIL3D[0].0 + 15 {
            let mut table = objects[1].clone();
            table.handle = Handle::new(handle);
            document
                .objects
                .insert(table.handle, ObjectType::ClassObject(table));
        }
        for object in &objects {
            document
                .objects
                .insert(object.handle, ObjectType::ClassObject(object.clone()));
        }
        for (object, (_, _, civil3d)) in objects.iter().zip(CIVIL3D) {
            let mut writer = DwgObjectWriter::new(&document).unwrap();
            let start = writer.output.len();
            writer.write_class_object(object);
            let written = &writer.output[start..];
            let civil3d = hex(civil3d);
            let (body, last) = civil3d.split_at(civil3d.len() - 1);
            let at = written
                .windows(body.len())
                .position(|window| window == body)
                .unwrap_or_else(|| panic!("{} differs from Civil 3D", object.dxf_name()));
            // Civil 3D pads the record's last byte with ones, this crate with zeros.
            let padding = last[0] ^ written[at + body.len()];
            assert_eq!(
                padding & padding.wrapping_add(1),
                0,
                "{}",
                object.dxf_name()
            );
            assert_eq!(
                written[at + body.len()] & padding,
                0,
                "{}",
                object.dxf_name()
            );
        }
    }

    #[test]
    fn mental_ray_class_version_is_not_shifted_from_r2013() {
        // From R2010 on the object's data stream has the same layout and its
        // strings go to the string stream, so the same object must give the
        // same data bits at R2010 and R2018; a shifted class version breaks
        // that.
        let object = ClassObject {
            handle: Handle::new(0x80),
            owner: Handle::new(0x7F),
            reactors: vec![Handle::new(0x7F)],
            xdictionary_handle: None,
            data: ClassObjectData::MentalRayRenderSettings(Box::new(MentalRayRenderSettings {
                base: RenderSettings {
                    class_version: 2,
                    name: "Draft".into(),
                    ..RenderSettings::default()
                },
                version: 2,
                ..MentalRayRenderSettings::default()
            })),
        };
        let write = |version| {
            let mut document = CadDocument::with_version(version);
            document
                .objects
                .insert(object.handle, ObjectType::ClassObject(object.clone()));
            let mut writer = DwgObjectWriter::new(&document).unwrap();
            writer.writer.reset();
            writer.write_class_object_data(&object.data);
            writer.writer.main().to_bytes_snapshot()
        };
        assert_eq!(write(DxfVersion::AC1024), write(DxfVersion::AC1032));
    }

    /// The data bits a ViewRepStandard's values occupy at `version`.
    fn view_rep_standard_bits(version: DxfVersion) -> i64 {
        let object = ClassObject {
            handle: Handle::new(0x80),
            owner: Handle::new(0x7F),
            reactors: vec![Handle::new(0x7F)],
            xdictionary_handle: None,
            data: ClassObjectData::ViewRepStandard(ViewRepStandard {
                values: [100, 0, 1, 0, 1, 1],
            }),
        };
        let mut document = CadDocument::with_version(version);
        document
            .objects
            .insert(object.handle, ObjectType::ClassObject(object.clone()));
        let mut writer = DwgObjectWriter::new(&document).unwrap();
        writer.writer.reset();
        writer.write_class_object_data(&object.data);
        writer.writer.main().position_in_bits()
    }

    /// The bits `values` occupy as bit-longs.
    fn bit_longs_bits(values: &[i32]) -> i64 {
        let mut writer = DwgMergedWriter::new(DwgVersion::AC24, DxfVersion::AC1027);
        for value in values {
            writer.write_bit_long(*value);
        }
        writer.main().position_in_bits()
    }

    #[test]
    fn r2010_view_rep_standard_writes_five_values() {
        assert_eq!(
            view_rep_standard_bits(DxfVersion::AC1024),
            bit_longs_bits(&[100, 0, 1, 0, 1])
        );
    }

    #[test]
    fn r2013_view_rep_standard_writes_six_values() {
        assert_eq!(
            view_rep_standard_bits(DxfVersion::AC1027),
            bit_longs_bits(&[100, 0, 1, 0, 1, 1])
        );
    }
}
