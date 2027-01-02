//! Readers for native class-registered non-graphical objects.

use crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
use crate::io::dwg::dwg_version::DwgVersion;
use crate::objects::*;
use crate::types::{DxfVersion, Handle, Vector3};

fn count(value: i32, reader: &DwgMergedReader) -> usize {
    reader.checked_count(i64::from(value)) as usize
}

/// `read_predefined_bit`: whether the R2013+ `has_predefined` flag follows
/// `display_index`. It does for RENDERSETTINGS, but not for
/// MENTALRAYRENDERSETTINGS (its body starts right after `display_index`;
/// consuming a bit there shifted every following field) nor for
/// RAPIDRTRENDERSETTINGS, which stores the flag after its own fields.
///
/// Every one of them keeps the stored class version in every file version:
/// the reference application stores 2 for RENDERSETTINGS, MENTALRAYRENDERSETTINGS
/// and RAPIDRTRENDERSETTINGS alike, from R2000 through R2018.
fn read_render_settings(reader: &mut DwgMergedReader, read_predefined_bit: bool) -> RenderSettings {
    let stored_version = reader.read_bit_long();
    RenderSettings {
        class_version: stored_version,
        name: reader.read_variable_text(),
        fog_enabled: reader.read_bit(),
        fog_background_enabled: reader.read_bit(),
        backfaces_enabled: reader.read_bit(),
        environment_image_enabled: reader.read_bit(),
        environment_image_filename: reader.read_variable_text(),
        description: reader.read_variable_text(),
        display_index: reader.read_bit_long(),
        has_predefined: if read_predefined_bit {
            reader.read_bit()
        } else {
            false
        },
    }
}

fn read_point_cloud_ramps(reader: &mut DwgMergedReader) -> Vec<PointCloudColorRamp> {
    let mut result = Vec::new();
    for _ in 0..count(reader.read_bit_long(), reader) {
        let id = reader.read_variable_text();
        let class_version = reader.read_bit_short();
        let mut colors = Vec::new();
        for _ in 0..count(reader.read_bit_long(), reader) {
            let color = reader.read_bit_long();
            colors.push(PointCloudRampColor {
                color,
                visible: reader.read_bit(),
            });
        }
        result.push(PointCloudColorRamp {
            id,
            class_version,
            colors,
            name: reader.read_variable_text(),
        });
    }
    result
}

fn read_point_cloud_definition(reader: &mut DwgMergedReader) -> PointCloudDefinition {
    PointCloudDefinition {
        class_version: reader.read_bit_long(),
        source_filename: reader.read_variable_text(),
        is_loaded: reader.read_bit(),
        // A 64-bit count stored as two raw longs, low half first.
        point_count: {
            let low = reader.read_raw_long() & 0xFFFF_FFFF;
            let high = reader.read_raw_long();
            low + (high << 32)
        },
        extents_min: reader.read_3bit_double(),
        extents_max: reader.read_3bit_double(),
    }
}

/// `None` when the record holds more than what is known of it, so that it is
/// kept as stored.
fn read_ac_me_scope(reader: &mut DwgMergedReader) -> Option<AcMeScope> {
    let release = [reader.read_byte(), reader.read_byte(), reader.read_byte()];
    let class_version = reader.read_bit_short();
    let kind = reader.read_byte();
    let empty = (0..72).all(|_| !reader.read_bit());
    let (objects, capacity, unused) = (reader.read_bit_long(), reader.read_bit_long(), reader.read_bit_long());
    let objects = (0..count(objects, reader))
        .map(|_| (reader.read_byte() == 0).then(|| Handle::from(reader.read_handle())))
        .collect::<Option<Vec<_>>>()?;
    let numbers: [i32; 13] = std::array::from_fn(|_| reader.read_bit_long());
    let state = numbers[6];
    let known = empty && unused == 0 && numbers.iter().enumerate().all(|(at, number)| at == 6 || *number == 0);
    let whole = reader.check_error().is_ok() && reader.main_remaining_bits() == 0;
    (known && whole).then_some(AcMeScope { release, class_version, kind, objects, capacity, state })
}

fn read_view_rep_handle(reader: &mut DwgMergedReader) -> Handle {
    Handle::from(reader.read_handle())
}

fn read_view_rep_guid(reader: &mut DwgMergedReader) -> ViewRepGuid {
    let data1 = reader.read_bit_long();
    let data2 = reader.read_bit_short();
    let data3 = reader.read_bit_short();
    let mut data4 = [0; 8];
    for item in &mut data4 {
        *item = reader.read_byte();
    }
    ViewRepGuid {
        data1,
        data2,
        data3,
        data4,
    }
}

fn read_view_rep_sketch_geometry(
    reader: &mut DwgMergedReader,
    type_code: i32,
) -> ViewRepSketchGeometry {
    match type_code {
        19 | 23 => ViewRepSketchGeometry::Line {
            type_code,
            first: reader.read_3bit_double(),
            second: reader.read_3bit_double(),
        },
        11 => ViewRepSketchGeometry::Circle {
            type_code,
            center: reader.read_3bit_double(),
            normal: reader.read_3bit_double(),
            direction: reader.read_3bit_double(),
            radius: reader.read_bit_double(),
            start_parameter: reader.read_bit_double(),
            end_parameter: reader.read_bit_double(),
            reserved: reader.read_bit_double(),
        },
        42 => {
            let flags = [reader.read_bit(), reader.read_bit()];
            let degree = reader.read_bit_short() as i32;
            let tolerance = reader.read_bit_double();
            let knot_header = [
                reader.read_bit_long(),
                reader.read_bit_long(),
                reader.read_bit_long(),
            ];
            let mut knots = Vec::with_capacity(count(knot_header[0], reader));
            for _ in 0..count(knot_header[0], reader) {
                knots.push(reader.read_bit_double());
            }
            let weight_header = [
                reader.read_bit_long(),
                reader.read_bit_long(),
                reader.read_bit_long(),
            ];
            let mut weights = Vec::with_capacity(count(weight_header[0], reader));
            for _ in 0..count(weight_header[0], reader) {
                weights.push(reader.read_bit_double());
            }
            let point_header = [
                reader.read_bit_long(),
                reader.read_bit_long(),
                reader.read_bit_long(),
            ];
            let mut control_points = Vec::with_capacity(count(point_header[0], reader));
            for _ in 0..count(point_header[0], reader) {
                control_points.push(reader.read_3bit_double());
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
            }
        }
        _ => ViewRepSketchGeometry::None,
    }
}

fn read_view_rep_model(reader: &mut DwgMergedReader) -> ViewRepModelGeometry {
    let model_id = reader.read_bit_long_long();
    let guid = read_view_rep_guid(reader);
    let marker = reader.read_byte();
    let mut transform = [0.0; 16];
    for item in &mut transform {
        *item = reader.read_bit_double();
    }
    let transform_version = reader.read_bit_long();
    let database_id = reader.read_bit_long_long();
    let geometry_version = reader.read_bit_long();
    let geometry_marker = reader.read_bit_long();
    let mut sketches = Vec::new();
    for _ in 0..count(reader.read_bit_long(), reader) {
        let id = reader.read_bit_long();
        let sketch_version = reader.read_bit_long();
        let mut references = Vec::new();
        for _ in 0..count(reader.read_bit_long(), reader) {
            references.push(ViewRepSketchReference {
                object: read_view_rep_handle(reader),
                flag: reader.read_bit(),
            });
        }
        let reserved = reader.read_bit_long();
        let enabled = reader.read_bit();
        let type_code = reader.read_bit_long();
        let geometry = read_view_rep_sketch_geometry(reader, type_code);
        let final_flag = reader.read_bit();
        sketches.push(ViewRepSketch {
            id,
            version: sketch_version,
            references,
            reserved,
            enabled,
            geometry,
            final_flag,
        });
    }
    ViewRepModelGeometry {
        model_id,
        guid,
        marker,
        transform,
        transform_version,
        database_id,
        geometry_version,
        geometry_marker,
        sketches,
    }
}

fn read_view_rep(reader: &mut DwgMergedReader) -> ViewRep {
    let header_values = [
        reader.read_bit_long(),
        reader.read_bit_long(),
        reader.read_bit_long(),
        reader.read_bit_long(),
        reader.read_bit_long(),
    ];
    let name = reader.read_variable_text();
    let scale = reader.read_bit_long();
    let header_status = reader.read_bit_long();
    let description = reader.read_variable_text();
    let source_id = reader.read_bit_long_long();
    let source_enabled = reader.read_bit();
    let source_version = reader.read_bit_long();
    // `source_version` counts the model geometry blocks; the record always
    // carries the first one.
    let first = read_view_rep_model(reader);
    let mut more_models = Vec::new();
    for _ in 0..count(source_version.saturating_sub(1), reader) {
        more_models.push(read_view_rep_model(reader));
    }
    let related_objects = [read_view_rep_handle(reader), read_view_rep_handle(reader)];
    let source_manager = read_view_rep_handle(reader);
    let owned_objects = [read_view_rep_handle(reader), read_view_rep_handle(reader)];
    let optional_objects = [read_view_rep_handle(reader), read_view_rep_handle(reader)];
    let position = reader.read_2raw_double();
    let rotation = reader.read_bit_double();
    let orientation = read_view_rep_handle(reader);
    let is_active = reader.read_bit();
    let projection = reader.read_bit_short();
    let linked_views = [read_view_rep_handle(reader), read_view_rep_handle(reader)];
    let mut section_sketches = Vec::new();
    for _ in 0..count(reader.read_bit_long(), reader) {
        let class_name = reader.read_variable_text();
        let path_count = count(reader.read_bit_short() as i32, reader);
        let mut objects = Vec::with_capacity(path_count.saturating_add(1));
        for _ in 0..=path_count {
            objects.push(read_view_rep_handle(reader));
        }
        section_sketches.push(ViewRepObjectPath {
            class_name,
            objects,
        });
    }
    let action_mode = reader.read_bit_long();
    let action = (action_mode != 0).then(|| read_view_rep_handle(reader));
    let has_parent = reader.read_bit();
    let parent = read_view_rep_handle(reader);
    let tail_version = reader.read_bit_long();
    let tail_state = reader.read_bit_long();
    let tail_id = reader.read_bit_long_long();
    let path_count = reader.read_bit_long();
    let path_version = reader.read_bit_long();
    let path_id = reader.read_bit_long_long();
    let has_block_path = reader.read_bit();
    let block_path = has_block_path.then(|| {
        let class_name = reader.read_variable_text();
        let block_path_version = reader.read_bit_long();
        let mut entries = Vec::new();
        for _ in 0..count(reader.read_bit_long(), reader) {
            entries.push(ViewRepBlockPathEntry {
                flag: reader.read_byte(),
                kind: reader.read_byte(),
                object: read_view_rep_handle(reader),
            });
        }
        ViewRepBlockPath {
            class_name,
            version: block_path_version,
            entries,
        }
    });
    let style = read_view_rep_handle(reader);
    ViewRep {
        header_values,
        name,
        scale,
        header_status,
        description,
        source_id,
        source_enabled,
        source_version,
        model_id: first.model_id,
        guid: first.guid,
        marker: first.marker,
        transform: first.transform,
        transform_version: first.transform_version,
        database_id: first.database_id,
        geometry_version: first.geometry_version,
        geometry_marker: first.geometry_marker,
        sketches: first.sketches,
        more_models,
        related_objects,
        source_manager,
        owned_objects,
        optional_objects,
        position,
        rotation,
        orientation,
        is_active,
        projection,
        linked_views,
        section_sketches,
        action_mode,
        action,
        has_parent,
        parent,
        tail_version,
        tail_state,
        tail_id,
        path_count,
        path_version,
        path_id,
        has_block_path,
        block_path,
        style,
    }
}

/// Map 3D's `CIrdBaseRecord`, whose length counts two bytes more than the
/// payload it stores.
fn read_object_data_payload(reader: &mut DwgMergedReader) -> Option<Vec<u8>> {
    reader.read_bit_short();
    reader.read_bit_long();
    reader.read_bit_long();
    let length = usize::try_from(reader.read_bit_long().checked_sub(2)?).ok()?;
    if (length as i64).saturating_mul(8) > reader.main_remaining_bits() {
        return None;
    }
    Some(reader.read_bytes(length))
}

pub fn read_class_object_data(
    reader: &mut DwgMergedReader,
    dxf_name: &str,
    version: DwgVersion,
    dxf_version: DxfVersion,
) -> Option<ClassObjectData> {
    let name = dxf_name.to_uppercase();
    let data = match name.as_str() {
        "IRD_DSC_DICT" => {
            let entry_count = count(reader.read_bit_long(), reader);
            let duplicate_cloning = reader.read_bit_short();
            let hard_owner = reader.read_byte() != 0;
            let mut entries = Vec::with_capacity(entry_count);
            for _ in 0..entry_count {
                let name = reader.read_variable_text();
                entries.push((name, Handle::from(reader.read_handle())));
            }
            reader.read_bit_double();
            ClassObjectData::ObjectDataDictionary(ObjectDataDictionary {
                entries,
                duplicate_cloning,
                hard_owner,
            })
        }
        "IRD_DSC_RECORD" => {
            let payload = read_object_data_payload(reader)?;
            let kind = reader.read_bit_long();
            let name = reader.read_variable_text();
            reader.read_bit_long();
            ClassObjectData::ObjectDataDescriptor(ObjectDataDescriptor {
                kind,
                name,
                payload,
            })
        }
        "IRD_OBJ_RECORD" => {
            let payload = read_object_data_payload(reader)?;
            ClassObjectData::ObjectDataRecord(ObjectDataRecord {
                table: Handle::from(reader.read_handle()),
                payload,
            })
        }
        "ACDBVIEWREPMODELSPACESOURCE" => {
            let enabled = reader.read_bit();
            let header_values = [
                reader.read_bit_long(),
                reader.read_bit_long(),
                reader.read_bit_long(),
                reader.read_bit_long(),
                reader.read_bit_long(),
                reader.read_bit_long(),
            ];
            let mut transform = [0.0; 16];
            for item in &mut transform {
                *item = reader.read_bit_double();
            }
            let source_version = reader.read_bit_long();
            let source_status = reader.read_bit_long();
            let model = Handle::from(reader.read_main_handle());
            let guid = read_view_rep_guid(reader);
            let references = [read_view_rep_handle(reader), read_view_rep_handle(reader)];
            let tail_values = [reader.read_bit_long(), reader.read_bit_long()];
            let orientation = read_view_rep_handle(reader);
            ClassObjectData::ViewRepModelSpaceSource(Box::new(ViewRepModelSpaceSource {
                enabled,
                header_values,
                transform,
                source_version,
                source_status,
                model,
                guid,
                references,
                tail_values,
                orientation,
            }))
        }
        "ACDBVIEWREP" => ClassObjectData::ViewRep(Box::new(read_view_rep(reader))),
        "ACDBVIEWREPSOURCEMGR" => {
            let has_source = reader.read_bit();
            // The handle stream carries the source only when there is one.
            let source = if has_source {
                Handle::from(reader.read_handle())
            } else {
                Handle::NULL
            };
            ClassObjectData::ViewRepSourceManager(ViewRepSourceManager {
                has_source,
                source,
                status: reader.read_bit_long(),
            })
        }
        "ACDBVIEWREPSTANDARD" => {
            let mut values = [0; 6];
            values[..ViewRepStandard::stored_len(dxf_version)].fill_with(|| reader.read_bit_long());
            ClassObjectData::ViewRepStandard(ViewRepStandard { values })
        }
        "ACDBVIEWREPORIENTATIONDEF" => ClassObjectData::ViewRepOrientationDefinition,
        "ACDBVIEWREPORIENTATION" => ClassObjectData::ViewRepOrientation(ViewRepOrientation {
            camera: reader.read_3bit_double(),
            target: reader.read_3bit_double(),
            normal: reader.read_3bit_double(),
        }),
        "ACDBVIEWREPSECTIONDEFINITION" => {
            ClassObjectData::ViewRepSectionDefinition(ViewRepSectionDefinition {
                version: reader.read_bit_long(),
                section_depth: reader.read_bit_double(),
                flags: [reader.read_bit_long(), reader.read_bit_long()],
            })
        }
        "ACDBSYMODELSPACEVIEWSELSET" => {
            let version = reader.read_bit_long();
            let mut entities = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader) {
                entities.push(Handle::from(reader.read_handle()));
            }
            ClassObjectData::ViewRepModelSpaceViewSelectionSet(ViewRepModelSpaceViewSelectionSet {
                version,
                entities,
            })
        }
        // AcDbSpatialIndex is an undocumented, host-rebuilt acceleration cache. The
        // previous field-level parse mis-read it (garbage extents and ids) and the
        // re-written object made ACAD reject the drawing (issue #80). Leave it
        // to the opaque path, which carries the record through verbatim.
        "SPATIAL_INDEX" => return None,
        "VLO-VL" => {
            let flags = reader.read_bit_long();
            let length = reader.read_bit_long().max(0) as usize;
            let mut values = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader) {
                values.push(match reader.read_byte() {
                    1 => VisualLispValue::Object(Handle::from(reader.read_handle())),
                    2 => VisualLispValue::Real(reader.read_bit_double()),
                    // Another kind of value: the record stays as it is.
                    _ => return None,
                });
            }
            if length > reader.remaining_bytes() {
                return None;
            }
            // 8-bit text in every version.
            let bytes = reader.read_bytes(length);
            let text = reader.decode_legacy_text(&bytes);
            ClassObjectData::VisualLispData(VisualLispData {
                flags,
                values,
                text,
            })
        }
        "LAYERFILTER" => {
            let mut names = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader) {
                names.push(reader.read_variable_text());
            }
            ClassObjectData::LayerFilter(LayerFilter { names })
        }
        "PARTIAL_VIEWING_INDEX" => {
            let num_entries = count(reader.read_bit_long(), reader);
            let has_entries = num_entries != 0 && reader.read_bit();
            let mut entries = Vec::with_capacity(num_entries);
            for _ in 0..num_entries {
                entries.push(PartialViewingIndexEntry {
                    extents_min: reader.read_3bit_double(),
                    extents_max: reader.read_3bit_double(),
                    object: Handle::from(reader.read_handle()),
                });
            }
            ClassObjectData::PartialViewingIndex(PartialViewingIndex {
                has_entries,
                entries,
            })
        }
        "VBA_PROJECT" => {
            if !version.r2000_plus() {
                return None;
            }
            // The BL is the size of the AcDb:VBAProject section payload, not
            // an inline array count. Older records may still carry the bytes
            // inline, so read them only when the record's main stream holds
            // the whole payload; otherwise the section owns the storage.
            let data_size = reader.read_bit_long();
            let inline_size = usize::try_from(data_size)
                .ok()
                .filter(|&size| (size as i64).saturating_mul(8) <= reader.main_remaining_bits());
            ClassObjectData::VbaProject(Box::new(VbaProject {
                storage: match inline_size {
                    Some(size) => crate::compound_file::StructuredStoragePayload::decode(
                        &reader.read_bytes(size),
                    ),
                    None => crate::compound_file::StructuredStoragePayload::default(),
                },
            }))
        }
        "SECTION_MANAGER" => {
            let is_live = reader.read_bit();
            let mut sections = Vec::new();
            for _ in 0..count(reader.read_bit_short() as i32, reader) {
                sections.push(Handle::from(reader.read_handle()));
            }
            ClassObjectData::SectionManager(SectionManager { is_live, sections })
        }
        "SECTION_SETTINGS" => {
            let current_type = reader.read_bit_long();
            let mut types = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader).min(4) {
                let section_type = reader.read_bit_long();
                let generation = reader.read_bit_long();
                let mut sources = Vec::new();
                for _ in 0..count(reader.read_bit_long(), reader) {
                    sources.push(Handle::from(reader.read_handle()));
                }
                let destination_block = Handle::from(reader.read_handle());
                let destination_file = reader.read_variable_text();
                let mut geometry = Vec::new();
                for _ in 0..count(reader.read_bit_long(), reader) {
                    geometry.push(SectionGeometrySettings {
                        geometry_count: reader.read_bit_long(),
                        index: reader.read_bit_long(),
                        flags: reader.read_bit_long(),
                        color: reader.read_cm_color(),
                        layer: reader.read_variable_text(),
                        linetype: reader.read_variable_text(),
                        linetype_scale: reader.read_bit_double(),
                        plot_style: reader.read_variable_text(),
                        lineweight: if version.r2000_plus() {
                            reader.read_bit_long()
                        } else {
                            0
                        },
                        face_transparency: reader.read_bit_short(),
                        edge_transparency: reader.read_bit_short(),
                        hatch_type: reader.read_bit_short(),
                        hatch_pattern: reader.read_variable_text(),
                        hatch_angle: reader.read_bit_double(),
                        hatch_spacing: reader.read_bit_double(),
                        hatch_scale: reader.read_bit_double(),
                    });
                }
                types.push(SectionTypeSettings {
                    section_type,
                    generation,
                    sources,
                    destination_block,
                    destination_file,
                    geometry,
                });
            }
            ClassObjectData::SectionSettings(SectionSettings {
                current_type,
                types,
            })
        }
        "LIGHTLIST" => {
            let class_version = reader.read_bit_long();
            let mut lights = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader) {
                lights.push(LightListEntry {
                    handle: Handle::from(reader.read_handle()),
                    name: reader.read_variable_text(),
                });
            }
            ClassObjectData::LightList(LightList {
                class_version,
                lights,
            })
        }
        "SUN" => ClassObjectData::Sun(Sun {
            class_version: reader.read_bit_long(),
            is_on: reader.read_bit(),
            color: reader.read_cm_color(),
            intensity: reader.read_bit_double(),
            has_shadow: reader.read_bit(),
            julian_day: reader.read_bit_long(),
            milliseconds: reader.read_bit_long(),
            is_daylight_savings_on: reader.read_bit(),
            shadow_type: reader.read_bit_long(),
            shadow_map_size: reader.read_bit_short(),
            shadow_softness: reader.read_byte(),
        }),
        "RENDERSETTINGS" => ClassObjectData::RenderSettings(read_render_settings(
            reader,
            version.r2013_plus(dxf_version),
        )),
        "MENTALRAYRENDERSETTINGS" => {
            let base = read_render_settings(reader, false);
            ClassObjectData::MentalRayRenderSettings(Box::new(MentalRayRenderSettings {
                base,
                version: reader.read_bit_long(),
                sampling_min: reader.read_bit_long(),
                sampling_max: reader.read_bit_long(),
                sampling_filter: reader.read_bit_short(),
                sampling_filter_width: reader.read_bit_double(),
                sampling_filter_height: reader.read_bit_double(),
                sampling_contrast: [
                    reader.read_bit_double(),
                    reader.read_bit_double(),
                    reader.read_bit_double(),
                    reader.read_bit_double(),
                ],
                shadow_mode: reader.read_bit_short(),
                shadow_maps_enabled: reader.read_bit(),
                ray_tracing_enabled: reader.read_bit(),
                ray_trace_depth: [
                    reader.read_bit_long(),
                    reader.read_bit_long(),
                    reader.read_bit_long(),
                ],
                global_illumination_enabled: reader.read_bit(),
                global_illumination_sample_count: reader.read_bit_long(),
                global_illumination_sample_radius_enabled: reader.read_bit(),
                global_illumination_sample_radius: reader.read_bit_double(),
                photons_per_light: reader.read_bit_long(),
                photon_trace_depth: [
                    reader.read_bit_long(),
                    reader.read_bit_long(),
                    reader.read_bit_long(),
                ],
                final_gathering_enabled: reader.read_bit(),
                final_gathering_ray_count: reader.read_bit_long(),
                final_gathering_sample_radius_state: [
                    reader.read_bit(),
                    reader.read_bit(),
                    reader.read_bit(),
                ],
                final_gathering_sample_radius: [reader.read_bit_double(), reader.read_bit_double()],
                light_luminance_scale: reader.read_bit_double(),
                diagnostics_mode: reader.read_bit_short(),
                diagnostics_grid_mode: reader.read_bit_short(),
                diagnostics_grid_size: reader.read_bit_double(),
                diagnostics_photon_mode: reader.read_bit_short(),
                diagnostics_bsp_mode: reader.read_bit_short(),
                export_mi_enabled: reader.read_bit(),
                description: reader.read_variable_text(),
                tile_size: reader.read_bit_long(),
                tile_order: reader.read_bit_short(),
                memory_limit: reader.read_bit_long(),
                diagnostics_samples_mode: reader.read_bit(),
                energy_multiplier: reader.read_bit_double(),
            }))
        }
        "RAPIDRTRENDERSETTINGS" => {
            let mut base = read_render_settings(reader, false);
            let rapid_version = reader.read_bit_long();
            let render_target = reader.read_bit_long();
            let render_level = reader.read_bit_long();
            let render_time = reader.read_bit_long();
            let lighting_model = reader.read_bit_long();
            let filter_type = reader.read_bit_long();
            let filter_width = reader.read_bit_double();
            let filter_height = reader.read_bit_double();
            base.has_predefined = reader.read_bit();
            ClassObjectData::RapidRtRenderSettings(RapidRtRenderSettings {
                base,
                version: rapid_version,
                render_target,
                render_level,
                render_time,
                lighting_model,
                filter_type,
                filter_width,
                filter_height,
            })
        }
        "GRADIENT_BACKGROUND" => ClassObjectData::GradientBackground(GradientBackground {
            class_version: reader.read_bit_long(),
            color_top: reader.read_bit_long() as u32,
            color_middle: reader.read_bit_long() as u32,
            color_bottom: reader.read_bit_long() as u32,
            horizon: reader.read_bit_double(),
            height: reader.read_bit_double(),
            rotation: reader.read_bit_double(),
        }),
        "GROUND_PLANE_BACKGROUND" => {
            ClassObjectData::GroundPlaneBackground(GroundPlaneBackground {
                class_version: reader.read_bit_long(),
                color_sky_zenith: reader.read_bit_long() as u32,
                color_sky_horizon: reader.read_bit_long() as u32,
                color_underground_horizon: reader.read_bit_long() as u32,
                color_underground_azimuth: reader.read_bit_long() as u32,
                color_near: reader.read_bit_long() as u32,
                color_far: reader.read_bit_long() as u32,
            })
        }
        "RAPIDRTRENDERENVIRONMENT" | "IBL_BACKGROUND" => {
            ClassObjectData::IblBackground(IblBackground {
                class_version: reader.read_bit_long(),
                enabled: reader.read_bit(),
                name: reader.read_variable_text(),
                rotation: reader.read_bit_double(),
                display_image: reader.read_bit(),
                secondary_background: Handle::from(reader.read_handle()),
            })
        }
        "IMAGE_BACKGROUND" => ClassObjectData::ImageBackground(ImageBackground {
            class_version: reader.read_bit_long(),
            filename: reader.read_variable_text(),
            fit_to_screen: reader.read_bit(),
            maintain_aspect_ratio: reader.read_bit(),
            use_tiling: reader.read_bit(),
            offset: reader.read_2bit_double(),
            scale: reader.read_2bit_double(),
        }),
        "SKYLIGHT_BACKGROUND" => ClassObjectData::SkyLightBackground(SkyLightBackground {
            class_version: reader.read_bit_long(),
            sun: Handle::from(reader.read_handle()),
        }),
        "SOLID_BACKGROUND" => ClassObjectData::SolidBackground(SolidBackground {
            class_version: reader.read_bit_long(),
            color: reader.read_bit_long() as u32,
        }),
        "RENDERENTRY" => ClassObjectData::RenderEntry(Box::new(RenderEntry {
            class_version: reader.read_bit_long(),
            image_filename: reader.read_variable_text(),
            preset_name: reader.read_variable_text(),
            view_name: reader.read_variable_text(),
            width: reader.read_bit_long(),
            height: reader.read_bit_long(),
            start_year: reader.read_bit_short(),
            start_month: reader.read_bit_short(),
            start_day: reader.read_bit_short(),
            start_hour: reader.read_bit_short(),
            start_minute: reader.read_bit_short(),
            start_second: reader.read_bit_short(),
            start_millisecond: reader.read_bit_short(),
            end_year: reader.read_bit_short(),
            end_month: reader.read_bit_short(),
            end_day: reader.read_bit_short(),
            end_hour: reader.read_bit_short(),
            end_minute: reader.read_bit_short(),
            end_second: reader.read_bit_short(),
            end_millisecond: reader.read_bit_short(),
            render_time: reader.read_bit_double(),
            memory_amount: reader.read_bit_long(),
            material_count: reader.read_bit_long(),
            light_count: reader.read_bit_long(),
            triangle_count: reader.read_bit_long(),
            display_index: reader.read_bit_long(),
        })),
        "RENDERENVIRONMENT" => ClassObjectData::RenderEnvironment(RenderEnvironment {
            class_version: reader.read_bit_long(),
            fog_enabled: reader.read_bit(),
            fog_background_enabled: reader.read_bit(),
            fog_color: [reader.read_byte(), reader.read_byte(), reader.read_byte()],
            fog_density_near: reader.read_bit_double(),
            fog_density_far: reader.read_bit_double(),
            fog_distance_near: reader.read_bit_double(),
            fog_distance_far: reader.read_bit_double(),
            environment_image_enabled: reader.read_bit(),
            environment_image_filename: reader.read_variable_text(),
        }),
        "RENDERGLOBAL" => ClassObjectData::RenderGlobal(RenderGlobal {
            class_version: reader.read_bit_long(),
            procedure: reader.read_bit_long(),
            destination: reader.read_bit_long(),
            save_enabled: reader.read_bit(),
            save_filename: reader.read_variable_text(),
            image_width: reader.read_bit_long(),
            image_height: reader.read_bit_long(),
            predefined_presets_first: reader.read_bit(),
            high_level_info: reader.read_bit(),
        }),
        "ACDBMOTIONPATH" | "MOTIONPATH" => ClassObjectData::MotionPath(MotionPath {
            class_version: reader.read_bit_long(),
            camera_path: Handle::from(reader.read_handle()),
            target_path: Handle::from(reader.read_handle()),
            view: Handle::from(reader.read_handle()),
            frames: reader.read_bit_short(),
            frame_rate: reader.read_bit_short(),
            corner_deceleration: reader.read_bit(),
        }),
        "ACDBCURVEPATH" | "CURVEPATH" => ClassObjectData::CurvePath(CurvePath {
            class_version: reader.read_bit_long(),
            entity: Handle::from(reader.read_handle()),
        }),
        "ACDBPOINTPATH" | "POINTPATH" => ClassObjectData::PointPath(PointPath {
            class_version: reader.read_bit_short(),
            point: reader.read_3bit_double(),
        }),
        "TVDEVICEPROPERTIES" => ClassObjectData::TvDeviceProperties(TvDeviceProperties {
            flags: reader.read_bit_long() as u32,
            max_regen_threads: reader.read_bit_short(),
            use_lut_palette: reader.read_bit_long(),
            alternate_highlight: reader.read_bit_long_long(),
            alternate_highlight_color: reader.read_bit_long_long(),
            geometry_shader_usage: reader.read_bit_long_long(),
            blending_mode: reader.read_bit_long(),
            antialiasing_level: reader.read_bit_double(),
            reserved_double: reader.read_bit_double(),
        }),
        "ACDBPOINTCLOUDDEF" | "POINTCLOUDDEF" => {
            ClassObjectData::PointCloudDefinition(read_point_cloud_definition(reader))
        }
        "ACDBPOINTCLOUDDEF_EX" | "ACDBPOINTCLOUDDEFEX" | "POINTCLOUDDEFEX" => {
            ClassObjectData::PointCloudDefinitionEx(read_point_cloud_definition(reader))
        }
        "ACDBPOINTCLOUDDEF_REACTOR" | "POINTCLOUDDEF_REACTOR" => {
            ClassObjectData::PointCloudDefinitionReactor(PointCloudDefinitionReactor {
                class_version: reader.read_bit_long(),
            })
        }
        "ACDBPOINTCLOUDDEF_REACTOR_EX" | "POINTCLOUDDEF_REACTOR_EX" => {
            ClassObjectData::PointCloudDefinitionReactorEx(PointCloudDefinitionReactor {
                class_version: reader.read_bit_long(),
            })
        }
        "ACDBPOINTCLOUDCOLORMAP" | "POINTCLOUDCOLORMAP" => {
            ClassObjectData::PointCloudColorMap(PointCloudColorMap {
                class_version: reader.read_bit_short(),
                default_intensity_scheme: reader.read_variable_text(),
                default_elevation_scheme: reader.read_variable_text(),
                default_classification_scheme: reader.read_variable_text(),
                color_ramps: read_point_cloud_ramps(reader),
                classification_color_ramps: read_point_cloud_ramps(reader),
            })
        }
        "NAVISWORKSMODELDEF" | "COORDINATION_MODEL_DEFINITION" => {
            ClassObjectData::NavisworksModelDefinition(NavisworksModelDefinition {
                flags: reader.read_bit_short(),
                path: reader.read_variable_text(),
                status: reader.read_bit(),
                extents_min: reader.read_3bit_double(),
                extents_max: reader.read_3bit_double(),
                host_drawing_visibility: reader.read_bit(),
            })
        }
        "CONTEXTDATAMANAGER" => {
            let object_context = Handle::from(reader.read_handle());
            let mut sub_managers = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader) {
                let handle = Handle::from(reader.read_handle());
                let mut entries = Vec::new();
                for _ in 0..count(reader.read_bit_long(), reader) {
                    entries.push(ContextDataEntry {
                        item: Handle::from(reader.read_handle()),
                        name: reader.read_variable_text(),
                    });
                }
                sub_managers.push(ContextDataSubManager { handle, entries });
            }
            ClassObjectData::ContextDataManager(ContextDataManager {
                object_context,
                sub_managers,
            })
        }
        "SUNSTUDY" => {
            let class_version = reader.read_bit_long();
            let setup_name = reader.read_variable_text();
            let description = reader.read_variable_text();
            let output_type = reader.read_bit_long();
            let (use_subset, sheet_set_name, sheet_subset_name) = if output_type == 0 {
                (
                    reader.read_bit(),
                    reader.read_variable_text(),
                    reader.read_variable_text(),
                )
            } else {
                (false, String::new(), String::new())
            };
            let select_dates_from_calendar = reader.read_bit();
            let mut dates = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader).min(10_000) {
                dates.push(SunStudyDate {
                    julian_day: reader.read_bit_long(),
                    milliseconds: reader.read_bit_long(),
                });
            }
            let select_range_of_dates = reader.read_bit();
            let (start_time, end_time, interval) = if select_range_of_dates {
                (
                    reader.read_bit_long(),
                    reader.read_bit_long(),
                    reader.read_bit_long(),
                )
            } else {
                (0, 0, 0)
            };
            let mut hours = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader).min(10_000) {
                hours.push(reader.read_bit());
            }
            ClassObjectData::SunStudy(Box::new(SunStudy {
                class_version,
                setup_name,
                description,
                output_type,
                use_subset,
                sheet_set_name,
                sheet_subset_name,
                select_dates_from_calendar,
                dates,
                select_range_of_dates,
                start_time,
                end_time,
                interval,
                hours,
                shade_plot_type: reader.read_bit_long(),
                viewport_count: reader.read_bit_long(),
                rows: reader.read_bit_long(),
                columns: reader.read_bit_long(),
                spacing: reader.read_bit_double(),
                lock_viewports: reader.read_bit(),
                label_viewports: reader.read_bit(),
                page_setup_wizard: Handle::from(reader.read_handle()),
                view: Handle::from(reader.read_handle()),
                visual_style: Handle::from(reader.read_handle()),
                text_style: Handle::from(reader.read_handle()),
            }))
        }
        "DATATABLE" => {
            let flags = reader.read_bit_short();
            let raw_column_count = reader.read_bit_long();
            let column_count = reader.checked_count(i64::from(raw_column_count)) as i32;
            let raw_row_count = reader.read_bit_long();
            let row_count = reader.checked_count(i64::from(raw_row_count)) as i32;
            if reader.checked_count(i64::from(column_count) * i64::from(row_count))
                != i64::from(column_count) * i64::from(row_count)
                || column_count < 0
                || row_count < 0
            {
                return None;
            }
            let name = reader.read_variable_text();
            let mut columns = Vec::with_capacity(column_count as usize);
            for _ in 0..column_count {
                let value_type = reader.read_bit_long();
                // Unknown schemas must keep the complete raw record: skipping
                // a cell would desynchronize all subsequent columns.
                let cell_type = DataTableCellType::from_code(value_type)?;
                if !cell_type.has_native_codec() {
                    return None;
                }
                let column_name = reader.read_variable_text();
                let mut rows = Vec::new();
                for _ in 0..count(row_count, reader) {
                    let mut value = DataTableValue::default();
                    match cell_type {
                        DataTableCellType::Integer => value.integer = reader.read_bit_long(),
                        DataTableCellType::Double => value.real = reader.read_bit_double(),
                        DataTableCellType::Text => value.text = reader.read_variable_text(),
                        DataTableCellType::Point => value.point = reader.read_3bit_double(),
                        kind if kind.is_object_id() => {
                            value.handle = Handle::from(reader.read_handle());
                        }
                        _ => return None,
                    }
                    rows.push(value);
                }
                columns.push(DataTableColumn {
                    value_type,
                    name: column_name,
                    rows,
                });
            }
            ClassObjectData::DataTable(DataTable {
                flags,
                name,
                row_count,
                columns,
            })
        }
        "DATALINK" => {
            let data_adapter = reader.read_variable_text();
            let description = reader.read_variable_text();
            let tooltip = reader.read_variable_text();
            let connection_string = reader.read_variable_text();
            let option = reader.read_bit_long();
            let update_option = reader.read_bit_long();
            let flags = reader.read_bit_long();
            let year = reader.read_bit_short();
            let month = reader.read_bit_short();
            let day = reader.read_bit_short();
            let hour = reader.read_bit_short();
            let minute = reader.read_bit_short();
            let second = reader.read_bit_short();
            let millisecond = reader.read_bit_short();
            let path_option = reader.read_bit_short();
            let status_flags = reader.read_bit_long();
            let update_status = reader.read_variable_text();
            let mut custom_data = Vec::new();
            // The connected objects are bare handles; the strings above
            // are all the link's text.
            for _ in 0..count(reader.read_bit_long(), reader) {
                custom_data.push(DataLinkCustomData {
                    target: Handle::from(reader.read_handle()),
                    value: String::new(),
                });
            }
            // Bit 8 of the DWG option says the data map follows: a custom data collection
            // (count, then name and value). AutoCAD shows the option without it (DXF, entget).
            let mut data_map = Vec::new();
            if option & DataLink::HAS_DATA_MAP != 0 {
                for _ in 0..count(reader.read_bit_long(), reader) {
                    data_map.push(super::entities::read_custom_table_data(reader, version));
                }
            }
            let option = option & !DataLink::HAS_DATA_MAP;
            ClassObjectData::DataLink(Box::new(DataLink {
                data_adapter,
                description,
                tooltip,
                connection_string,
                option,
                update_option,
                flags,
                year,
                month,
                day,
                hour,
                minute,
                second,
                millisecond,
                path_option,
                status_flags,
                update_status,
                custom_data,
                data_map,
                hard_owner: Handle::from(reader.read_handle()),
            }))
        }
        "ACDBPERSSUBENTMANAGER" | "PERSUBENTMGR" => {
            let class_version = reader.read_bit_long();
            let reserved_zero = reader.read_bit_long();
            let reserved_two = reader.read_bit_long();
            let associated_step_count = reader.read_bit_long();
            let associated_subentity_count = reader.read_bit_long();
            let mut steps = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader) {
                steps.push(reader.read_bit_long());
            }
            let mut subentities = Vec::new();
            for _ in 0..count(reader.read_bit_long(), reader) {
                subentities.push(reader.read_bit_long());
            }
            ClassObjectData::PersistentSubentityManager(PersistentSubentityManager {
                class_version,
                reserved_zero,
                reserved_two,
                associated_step_count,
                associated_subentity_count,
                steps,
                subentities,
            })
        }
        "GEOMAPIMAGE" => ClassObjectData::GeoMapImage(GeoMapImage {
            class_version: reader.read_bit_long(),
            origin: Vector3::new(
                reader.read_raw_double(),
                reader.read_raw_double(),
                reader.read_raw_double(),
            ),
            image_size: reader.read_2raw_double(),
            display_properties: reader.read_bit_short(),
            clipping_enabled: reader.read_bit(),
            brightness: reader.read_byte(),
            contrast: reader.read_byte(),
            fade: reader.read_byte(),
        }),
        "ACDBDETAILVIEWSTYLE" | "DETAILVIEWSTYLE" => {
            let base = ModelDocViewStyle {
                class_version: reader.read_bit_short(),
                description: reader.read_variable_text(),
                modified_for_recompute: reader.read_bit(),
                display_name: if version.r2018_plus(dxf_version) {
                    reader.read_variable_text()
                } else {
                    String::new()
                },
                flags: if version.r2018_plus(dxf_version) {
                    reader.read_bit_long()
                } else {
                    0
                },
            };
            ClassObjectData::DetailViewStyle(Box::new(DetailViewStyle {
                base,
                class_version: reader.read_bit_short(),
                flags: reader.read_bit_long(),
                identifier_style: Handle::from(reader.read_handle()),
                identifier_color: reader.read_cm_color(),
                identifier_height: reader.read_bit_double(),
                identifier_excluded_characters: reader.read_variable_text(),
                identifier_offset: reader.read_bit_double(),
                identifier_placement: reader.read_byte(),
                arrow_symbol: Handle::from(reader.read_handle()),
                arrow_symbol_color: reader.read_cm_color(),
                arrow_symbol_size: reader.read_bit_double(),
                boundary_linetype: Handle::from(reader.read_handle()),
                boundary_lineweight: reader.read_bit_long(),
                boundary_color: reader.read_cm_color(),
                view_label_text_style: Handle::from(reader.read_handle()),
                view_label_text_color: reader.read_cm_color(),
                view_label_text_height: reader.read_bit_double(),
                view_label_attachment: reader.read_bit_long(),
                view_label_offset: reader.read_bit_double(),
                view_label_alignment: reader.read_bit_long(),
                view_label_pattern: reader.read_variable_text(),
                connection_linetype: Handle::from(reader.read_handle()),
                connection_lineweight: reader.read_bit_long(),
                connection_color: reader.read_cm_color(),
                border_linetype: Handle::from(reader.read_handle()),
                border_lineweight: reader.read_bit_long(),
                border_color: reader.read_cm_color(),
                model_edge: reader.read_byte(),
            }))
        }
        "ACDBSECTIONVIEWSTYLE" | "SECTIONVIEWSTYLE" => {
            let base = ModelDocViewStyle {
                class_version: reader.read_bit_short(),
                description: reader.read_variable_text(),
                modified_for_recompute: reader.read_bit(),
                display_name: if version.r2018_plus(dxf_version) {
                    reader.read_variable_text()
                } else {
                    String::new()
                },
                flags: if version.r2018_plus(dxf_version) {
                    reader.read_bit_long()
                } else {
                    0
                },
            };
            ClassObjectData::SectionViewStyle(Box::new(SectionViewStyle {
                base,
                class_version: reader.read_bit_short(),
                flags: reader.read_bit_long(),
                identifier_style: Handle::from(reader.read_handle()),
                identifier_color: reader.read_cm_color(),
                identifier_height: reader.read_bit_double(),
                arrow_start_symbol: Handle::from(reader.read_handle()),
                arrow_end_symbol: Handle::from(reader.read_handle()),
                arrow_symbol_color: reader.read_cm_color(),
                arrow_symbol_size: reader.read_bit_double(),
                identifier_excluded_characters: reader.read_variable_text(),
                arrow_symbol_extension_length: reader.read_bit_double(),
                plane_linetype: Handle::from(reader.read_handle()),
                plane_lineweight: reader.read_bit_long(),
                plane_color: reader.read_cm_color(),
                bend_linetype: Handle::from(reader.read_handle()),
                bend_lineweight: reader.read_bit_long(),
                bend_color: reader.read_cm_color(),
                bend_line_length: reader.read_bit_double(),
                end_line_length: reader.read_bit_double(),
                view_label_text_style: Handle::from(reader.read_handle()),
                view_label_text_color: reader.read_cm_color(),
                view_label_text_height: reader.read_bit_double(),
                view_label_attachment: reader.read_bit_long(),
                view_label_offset: reader.read_bit_double(),
                view_label_alignment: reader.read_bit_long(),
                view_label_pattern: reader.read_variable_text(),
                hatch_color: reader.read_cm_color(),
                hatch_background_color: reader.read_cm_color(),
                hatch_pattern: reader.read_variable_text(),
                hatch_scale: reader.read_bit_double(),
                hatch_transparency: reader.read_bit_long(),
                reserved_flags: [reader.read_bit(), reader.read_bit()],
                identifier_position: reader.read_bit_long(),
                identifier_offset: reader.read_bit_double(),
                arrow_position: reader.read_bit_long(),
                end_line_overshoot: reader.read_bit_double(),
                hatch_angles: {
                    let mut angles = Vec::new();
                    for _ in 0..count(reader.read_bit_long(), reader) {
                        angles.push(reader.read_bit_double());
                    }
                    angles
                },
            }))
        }
        "ACMECOMMANDHISTORY" => ClassObjectData::AcMeCommandHistory(AcMeCommandHistory {
            class_version: reader.read_bit_short(),
        }),
        "ACMESCOPE" => ClassObjectData::AcMeScope(read_ac_me_scope(&mut reader.clone())?),
        "ACMESTATEMGR" => ClassObjectData::AcMeStateManager(AcMeStateManager {
            class_version: reader.read_bit_short(),
        }),
        "CSACDOCUMENTOPTIONS" => ClassObjectData::CsacDocumentOptions(CsacDocumentOptions {
            class_version: reader.read_bit_short(),
            raw_dwg_data: Some(reader.raw_merged_data()),
            raw_dwg_handle_bits: reader.get_handle_bits(),
            raw_dwg_version: Some(dxf_version),
        }),
        _ => return None,
    };
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::read_class_object_data;
    use crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
    use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
    use crate::io::dwg::dwg_version::DwgVersion;
    use crate::objects::ClassObjectData;
    use crate::types::DxfVersion;

    /// Reads a record holding `values` as bit-longs; a sentinel follows, so
    /// the read must stop exactly at the record's end.
    fn view_rep_standard_values(dxf: DxfVersion, values: &[i32]) -> [i32; 6] {
        let mut writer = DwgMergedWriter::new(DwgVersion::AC18, DxfVersion::AC1018);
        for value in values {
            writer.write_bit_long(*value);
        }
        writer.write_bit_long(0x77);
        let mut reader = DwgMergedReader::new(writer.merge(), dxf, writer.handle_start_bits());
        let data =
            read_class_object_data(&mut reader, "ACDBVIEWREPSTANDARD", DwgVersion::AC24, dxf)
                .expect("view rep standard");
        assert_eq!(reader.read_bit_long(), 0x77, "record length");
        reader.check_error().expect("view rep standard bits");
        match data {
            ClassObjectData::ViewRepStandard(value) => value.values,
            other => panic!("expected a view rep standard, got {other:?}"),
        }
    }

    #[test]
    fn r2010_view_rep_standard_reads_five_values() {
        assert_eq!(
            view_rep_standard_values(DxfVersion::AC1024, &[100, 0, 1, 0, 1]),
            [100, 0, 1, 0, 1, 0]
        );
    }

    #[test]
    fn r2013_view_rep_standard_reads_six_values() {
        assert_eq!(
            view_rep_standard_values(DxfVersion::AC1027, &[100, 0, 1, 0, 1, 1]),
            [100, 0, 1, 0, 1, 1]
        );
    }

    #[test]
    fn r2018_view_rep_standard_reads_six_values() {
        assert_eq!(
            view_rep_standard_values(DxfVersion::AC1032, &[100, 0, 1, 0, 1, 1]),
            [100, 0, 1, 0, 1, 1]
        );
    }
}
