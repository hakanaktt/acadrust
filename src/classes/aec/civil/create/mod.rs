//! Civil objects encoded from named fields.
//!
//! Every record is written from its fields; the grammar of each record, the
//! support objects a kind needs and what the reference application does
//! with a written drawing are in `docs/civil-write.md`.

mod alignment;
mod alignment_labels;
mod arrangement;
mod assembly;
mod assoc;
mod band_styles;
mod bands;
mod box_graphic;
mod catchment;
mod catchment_label;
mod catchment_label_edit;
mod corridor;
mod corridor_build;
mod corridor_feature_lines;
mod corridor_record;
pub(super) use corridor_record::name_built as name_built_corridor;
mod default_styles;
mod depth_label_edit;
mod elevation_ranges;
mod engine;
mod flowpath_label;
mod general_segment_labels;
mod grading;
mod grading_add;
mod grading_edit;
mod grading_entity;
mod grading_style;
mod grid;
mod groups;
mod intersection;
mod label_style;
mod labels;
mod mass_haul;
mod merge;
mod net_labels;
mod net_labels_edit;
mod network;
mod network_content;
mod network_families;
mod network_sizes;
mod network_structure_sizes;
mod offset_label_edit;
mod parcel_segment_label;
mod parcel_style;
mod paste;
mod pipe_section_labels;
mod plan_prod_label_group_edit;
mod plan_prod_label_groups;
mod points;
mod pressure;
mod pressure_content;
mod pressure_fittings;
mod pressure_sizes;
mod profile;
mod profile_view;
mod proxies;
mod sample_line_labels;
mod sample_lines;
mod section_band;
mod section_grade_break;
mod section_gradebreak_labels;
mod section_label_edit;
mod section_labels;
mod section_view;
mod section_view_labels;
mod segment_label_edit;
mod segment_label_style;
mod segment_tables;
mod single_label_edit;
mod site;
mod station_elevation_labels;
mod stormwater;
mod stormwater_context;
mod style_assign;
mod style_choice;
mod style_copy;
mod style_display;
mod support;
mod surface_contour_label_group;
mod surface_contour_label_group_edit;
mod surface_labels;
mod surface_style;
mod surface_style_edit;
mod survey_figure;
mod templates;
mod tin;
mod tin_fill;
mod tree;
mod user_properties;
mod valignment_entity_labels;
mod valignment_label_group_edit;
mod valignment_labels;
mod valignment_station_labels;

pub use surface_contour_label_group::add_surface_contour_label_group;
pub use surface_contour_label_group_edit::{remove_surface_contour_label_group, set_surface_contour_label_group_style};
pub use surface_contour_label_group::SurfaceContourLabelGroup;

pub use single_label_edit::{
    add_alignment_single_label, add_anchored_station_offset_label, add_station_offset_label,
    remove_alignment_single_label, remove_station_offset_label, set_alignment_single_label,
    set_station_offset_label, AlignmentSingleLabelCreate, AlignmentSingleLabelKind,
    AlignmentSingleLabelUpdate, AnchoredStationOffsetLabelCreate, StationOffsetLabelCreate,
    StationOffsetLabelUpdate,
};

pub use proxies::adopt_proxies;
pub use alignment::{
    add_alignment, add_alignment_of_kind, add_alignment_with_best_fit_regression,
    add_alignment_with_curves, add_alignment_with_curves_at, add_alignment_with_style,
    add_curb_return, add_curb_return_with, add_curb_return_with_profile, add_design_speeds,
    add_offset_alignment, add_offset_alignment_with_style, add_offset_alignment_with_widenings,
    add_station_equations, add_superelevation, remove_alignment, remove_profile,
    set_alignment_elements, AlignmentKind, BestFitRegression, CriticalStation, CriticalStationKind,
    CurbReturnCurve, CurbReturnProfile, SuperelevationCurve, VertexCurve, Widening,
};
pub use alignment_labels::{
    add_alignment_element_label, add_alignment_label_group, add_alignment_label_group_with_raw_run,
    add_alignment_label_group_with_record, remove_alignment_label_group, set_alignment_label_group,
    AlignmentElementLabelCarried, AlignmentElementLabelGroup, AlignmentElementLabelKind,
    AlignmentGroupLabel, AlignmentLabelGroup, AlignmentLabelGroupKind, AlignmentLabelGroupUpdate,
    AlignmentUpdateLabel, LabelKeyValue, LabelOverrideProperty, LabelOverrideValue,
};
pub use assembly::{
    add_assembly, add_assembly_with_style, add_pkt_subassembly, add_pkt_subassembly_on,
    copy_assembly, name_counter, remove_assembly, remove_subassembly, set_name_counter,
    set_subassembly_cells, PktSource, SubassemblyUpdate, SURFACE_NAMES,
};
pub use catchment::{add_catchment, set_catchment_name};
pub use catchment_label::{add_catchment_area_label, NewCatchmentAreaLabel};
pub use flowpath_label::{add_flow_path_label, flip_flow_path_label, remove_flow_path_label, NewFlowPathLabel};
pub use catchment_label_edit::{
    drag_catchment_area_label, flip_catchment_area_label, remove_catchment_area_label,
    set_catchment_area_label_text_override,
};
pub use corridor::{
    add_corridor, add_corridor_with, add_corridor_with_style, remove_corridor,
    set_corridor_region_stations, set_corridor_region_targets,
};
pub use corridor_build::{set_built_corridor, set_corridor_definition, CorridorBuild, CorridorLine};
pub use corridor_feature_lines::{
    add_corridor_feature_line, add_corridor_feature_lines_in_site, CorridorFeatureLineCarry,
    CorridorFeatureLineEntry, CorridorFeatureLineSite,
};
pub use depth_label_edit::{
    remove_section_view_depth_label, set_section_view_depth_label, SectionViewDepthLabelUpdate,
};
pub use general_segment_labels::{
    add_general_segment_label, add_general_segment_note, remove_general_segment_label,
    set_general_segment_label_position, GeneralSegmentPosition,
};
pub use label_group_edit::{
    remove_band_section_label_group, set_band_section_label_group, BandSectionLabelGroupKind,
    BandSectionLabelGroupUpdate, LabelGroupSettingsEdit,
};
pub use net_labels::{
    add_pipe_label, add_pipe_profile_label, add_spanning_pipe_label, add_structure_label,
    add_structure_profile_label,
};
pub use net_labels_edit::{
    remove_network_label, set_network_label, set_network_label_style, NetworkLabelUpdate,
};
pub use offset_label_edit::remove_offset_elevation_label;
pub use offset_label_edit::set_offset_elevation_label_style;
pub use offset_label_edit::set_offset_elevation_label_values;
pub use plan_prod_label_group_edit::{
    remove_plan_prod_label_group, set_plan_prod_label_group_drag, PlanProdLabelDrag,
    PlanProdLabelGroupKind,
};
pub use plan_prod_label_groups::{add_match_line_label_group, add_view_frame_label_group};
pub use section_band::{add_section_data_band_label_group, add_vertical_geometry_band_label_group};
pub use section_grade_break::add_section_grade_break_label_group;
pub use section_gradebreak_labels::{
    add_section_gradebreak_labels, default_gradebreak_class_run, GradeBreakLabels,
};
pub use section_label_edit::{
    remove_section_label, remove_section_label_group, set_section_corridor_point_group_style,
    set_section_label_override, SectionLabelGroupKind,
};
pub use section_labels::{
    add_section_corridor_point_group, add_section_minor_offset_label_group,
    add_section_offset_label_group, add_section_segment_label_group,
};
pub use segment_label_edit::{remove_segment_label, set_segment_label, SegmentLabelUpdate};
pub use segment_label_style::set_segment_label_line_style;
pub use style_assign::{alignment_style, profile_style, set_alignment_style, set_profile_style};
pub use style_choice::{civil_style_named, civil_styles, CivilStyleKind};
pub use style_display::{set_style_display, style_display, StyleComponentEdit, StyleDisplay, StyleDisplayEdit};
pub use style_copy::{copy_style_from, duplicate_style};
pub use surface_labels::{
    add_spot_elevation_label, add_surface_slope_label, remove_spot_elevation_label,
    remove_surface_slope_label, set_spot_elevation_label_position,
    set_surface_slope_label_position,
};
pub use elevation_ranges::{set_surface_elevation_ranges, MAX_ELEVATION_RANGES};
pub use surface_style::{
    set_surface_contour_intervals, set_surface_elevations_in_3d, set_surface_style,
    set_surface_style_shown, surface_elevations_in_3d, surface_style,
};
pub use surface_style_edit::set_surface_watershed_label_style;
pub use valignment_entity_labels::{
    add_valignment_entity_label_group, set_valignment_entity_label_group_anchor, EntityLabelGroup,
    EntityLabelKind,
};
pub use valignment_label_group_edit::{
    remove_valignment_label_group, set_valignment_label_group, set_valignment_minor_station_interval,
    ValignmentLabelGroupKind, ValignmentLabelGroupUpdate,
};
pub use valignment_labels::{
    add_valignment_curve_label_group, add_valignment_pvi_label_group, default_class_run,
    default_pvi_class_run, ClassRun, CurveKind, CurveLabelGroup, PviLabelGroup,
};
pub use valignment_station_labels::{
    add_valignment_station_label_group, StationLabelGroup, StationLabelGroupKind,
};

pub use bands::{BandKind, BandStagger, ProfileViewBand};
pub use engine::{set_surface_engine, GridNodes, Overlay, SurfaceEngine, Triangulation};
pub use grading::{
    add_grading_criteria_set, add_grading_group_in_site, add_grading_group_named, add_grading_group_tree,
    add_grading_group_with_members, set_grading_criteria_flags, set_grading_group_name, set_grading_criteria_values, GradingCriteriaFlags, GradingCriteriaValues,
    STANDARD_CRITERIA_SET,
};
pub use grading_edit::{
    grading_tools_criteria, remove_grading, rename_grading_criteria_set, set_grading_criteria, set_grading_group_site, set_grading_group_surfaces, set_grading_group_settings,
    set_grading_tools_criteria, GradingCriteriaUpdate,
};
pub use grading_add::{add_grading_infill, add_grading_to_distance, add_grading_to_distance_as, grade_to_distance_of, grading_criteria_of, infill_group, infill_style, remove_grading_infill, remove_grading_to_distance, remove_grading_to_distance_keeping, set_grading_styles, GradeInfill, GradeTarget, GradeToDistance, GradingHandles, KeptRecord};
pub use grading_entity::{add_grading_minimal, add_grading_pool_head, grading_anchor, grading_second_anchor, GradingSkeleton};
pub use grid::{
    add_dem_grid_surface, add_empty_grid_surface, add_grid_volume_surface, add_tin_volume_surface,
    add_tin_volume_surface_bounded, dem_grid, VolumeBoundary,
};
pub use groups::{
    add_point_group, add_point_group_query, point_group_query, set_point_group,
    set_point_group_draw_order, set_point_group_overrides, set_point_group_query,
    set_point_group_styles, Comparison, PointAttribute, PointQuery, QueryConstant, QueryExpression,
};
pub use intersection::{
    add_intersection, add_intersection_location_label, add_intersection_with,
    add_intersection_with_curb_return_profiles, add_intersection_with_curb_returns, remove_intersection,
    set_intersection_description, CurbReturnProfiles, IntersectionOffsets,
    CURB_RETURN_MARGIN,
};
pub use label_style::{
    add_label_style, add_new_label_style, add_point_label_style, label_style, remove_label_style,
    set_label_style, LabelStyle, NewLabelKind,
};
pub use mass_haul::{
    add_mass_haul_line, balance_display_curve, curve_interpolation, free_haul_shifted,
    mass_haul_balance_points, min_line_crossing, remove_mass_haul_line, remove_mass_haul_view,
    set_mass_haul_balance_points, zero_crossing, INTERNAL_VOLUME_STEP,
};
pub use merge::{add_tin_surface_merged, MergeKeep};
pub use network::set_structure_part_size;
pub use network::{
    add_pipe, add_pipe_network, add_pipe_of_family, add_pipe_of_size, add_structure,
    add_structure_of_family, connect_pipe, network_part_families, network_pipe_sizes,
    remove_network, remove_pipe, remove_structure, set_network_part_name, set_pipe_part_size,
    set_pipe_slope, set_pipe_values, set_structure_values, PipeSlope, PipeValuesUpdate,
    StructureValuesUpdate,
};
pub use network_structure_sizes::{
    add_structure_of_size, network_structure_size_fields, StructureSizeChoice,
};
pub use parcel_segment_label::{
    add_parcel_area_label, add_parcel_segment_label, remove_parcel_area_label,
    set_parcel_area_label_position,
};
pub use grading_style::{add_new_grading_style, grading_style_settings, set_grading_style_settings, GradingStyleSettings, NEW_GRADING_STYLE};
pub use parcel_style::{
    add_new_marker_style, add_new_parcel_style, marker_style_settings, parcel_style_settings,
    set_marker_style_settings, set_parcel_style_settings, MarkerShape, MarkerStyleSettings,
    ParcelStyleComponent, ParcelStyleHatch, ParcelStyleSettings, NEW_PARCEL_NAME_TEMPLATE,
};
pub use paste::{
    add_tin_surface_composite, rebuild_surfaces_pasting, rebuild_tin_surface,
    set_tin_surface_definitions, set_tin_surface_grading_group, set_tin_surface_stored_triangles, set_tin_surface_triangles,
};
pub use pipe_section_labels::{
    add_pipe_section_label, remove_pipe_section_label, set_pipe_section_label,
};
pub use points::{
    add_cogo_point, add_cogo_points, ambient_precision, cogo_points, create_cogo_point,
    point_creation_layer, point_creation_settings, remove_cogo_point, remove_cogo_point_label,
    set_cogo_point, set_cogo_point_label_style, set_cogo_point_name, set_cogo_point_names, set_cogo_point_positions, set_point_creation_settings,
    transformation_applied, weed_settings, AmbientPrecision, PointCreationSettings, WeedSettings,
    NO_ELEVATION,
};
pub use pressure::{
    add_pressure_appurtenance, add_pressure_arc_pipe, add_pressure_cross, add_pressure_fitting,
    add_pressure_network, add_pressure_part, add_pressure_pipe, add_pressure_pipe_of_size,
    add_pressure_tee, connect_pressure_parts, pressure_part_descriptions, remove_pressure_part,
    split_pressure_pipe,
};
pub use profile::{
    add_offset_profile, add_profile, add_profile_entities, add_profile_with_curves,
    add_profile_with_style, add_static_profile, add_surface_profile,
    add_surface_profile_with_chain, set_profile_pvis, ProfileEntity, VerticalCurve,
};
pub use profile_view::{
    add_profile_view, add_profile_view_style, add_profile_view_style_with,
    add_profile_view_with_bands, add_profile_view_with_range, add_profile_view_with_style,
    remove_profile_view, set_profile_view_band, set_profile_view_name, set_profile_view_style,
    set_profile_view_style_vertical_exaggeration, ProfileViewBandUpdate,
};
pub use sample_line_labels::{
    add_sample_line_labeling, remove_sample_line_labeling, set_sample_line_labeling,
};
pub use sample_lines::{
    add_sample_line, add_sample_line_group, add_sample_line_through, add_sections,
    remove_sample_line, remove_sample_line_group, remove_section, remove_section_corridor,
    set_sample_line_stations, SampleLineUpdate,
};
pub use section_view::{add_section_view, add_section_view_group, set_section_view_location};
pub use section_view_labels::{add_offset_elevation_label, add_section_view_depth_label};
pub use segment_tables::{add_segment_table, remove_segment_table};
pub use site::{
    add_alignment_on_site, add_closed_feature_line, add_empty_lot_line, add_feature_line,
    add_feature_line_from, add_feature_line_vertices, add_feature_line_with, add_lot_line,
    add_lot_line_with, add_parcel, add_parcel_drawn_rings, add_parcel_meeting,
    add_parcel_segment_record, add_parcel_style, add_parcel_without_segment, add_site,
    auto_corridor_feature_line_vertices, auto_feature_line_vertices, dissolve_parcel_union,
    feature_line_closed, feature_line_vertices, lot_line_attachment, lot_line_pieces, parcel_at,
    parcel_info, parcel_name, parcel_properties, parcel_style_choices, parcel_style_info,
    remove_lot_line_piece, remove_parcel_segment, renumber_parcels, set_feature_line_vertices,
    set_lot_line, raise_lot_line,
    set_parcel_info, set_parcel_name, set_parcel_properties, set_parcel_style_created_by, set_parcel_style_info,
    set_site_description, set_site_name, set_site_settings, site_settings, union_parcels,
    write_feature_style_root, DrawnRing, FeatureLineOrigin, FeatureLineStyle, FeatureLineVertex,
    LotLineOptions, LotLinePiece, ParcelInfo, ParcelProperties, ParcelStyleChoices, SiteSettings,
    StyleInfo, PARCEL_NUMBER, PARCEL_STYLE_NAME,
};
pub use site::{feature_line_breaks, grading_face_rings, site_geometry, site_grading_faces, site_grading_styles, site_gradings, SiteGeometry, SiteGrading};
pub use station_elevation_labels::{
    add_profile_view_depth_label, add_station_elevation_label, remove_profile_view_depth_label,
    remove_station_elevation_label, set_profile_view_depth_label, set_station_elevation_label,
};
pub use stormwater::{
    add_channel, add_pond, add_underground_storage, remove_pond, set_pond_style,
    stormwater_component_versions, stormwater_model_context, stormwater_schema_root,
    StormWaterComponentContext, StormWaterComponentVersions, StormWaterModelContext,
};
pub use stormwater_context::{
    add_basic_analysis_parameters, add_connection_component, add_depth_area_volume_table,
    add_drainage_connector, add_identity_component, add_outlet_details,
    add_volume_geometry_component, attach_component_versions, attach_extension_dictionary,
    attach_mesh_data_schema, attach_pond_native_records, attach_pond_style,
    attach_pond_style_chain, attach_pond_style_families, attach_schema_root,
    attach_stage_storage_design_table, set_connection_connector,
};
pub use support::ensure_civil;
pub use survey_figure::{
    add_survey_figure, add_survey_figure_curved, delete_survey_figure_point,
    insert_survey_figure_point, move_survey_figure_vertex, set_survey_figure_elevation,
};
pub use tin::{
    add_empty_tin_surface, add_tin_surface, add_tin_surface_boundary, add_tin_surface_breakline,
    add_tin_surface_copy, add_tin_surface_edit, add_tin_surface_from_triangles,
    add_tin_surface_hidden, add_tin_surface_point_file, add_tin_surface_with,
    add_tin_surface_with_crossing, add_tin_surface_with_hidden, add_tin_surface_with_properties,
    command_surface_style, default_surface_style, object_layer, remove_tin_surface, SurfaceProperties,
};
pub use user_properties::{
    add_point_choice_property, add_point_property, add_point_property_classification,
    point_properties, set_cogo_point_property,
};

mod label_group_edit;
mod label_style_more_kinds;
