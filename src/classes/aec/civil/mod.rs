//! Civil 3D classes.
//!
//! Alignments, profiles, surfaces, corridors, and their labels and styles are
//! registered `AECC_*` classes built on the AEC base classes, so the DWG
//! reader keeps them in the Arch containers ([`ToolsetEntity`] and
//! [`ToolsetObject`]) and same-version saves write the
//! native body back unchanged. This module names each class and reads the
//! geometry the class body stores.

mod alignment;
pub mod create;
pub mod pkt;
mod bits;
mod cogo;
mod corridor;
mod grading;
mod grid;
mod intersection;
mod labels;
mod label_style;
pub mod partcatalog;
mod section_bands;
mod section_grade_breaks;
mod section_labels;
mod network;
mod net_labels;
mod offset_labels;
mod depth_labels;
mod surface_labels;
mod plan_prod_labels;
mod catchment_labels;
mod catchments;
mod parameters;
mod profile;
mod sample_lines;
mod section;
mod stormwater;
pub(crate) mod style;
mod subassembly;
mod tin;
mod survey;
mod parcel_segments;
mod segment_labels;
mod topology;
mod view_frames;

pub use alignment::{
    display_station, AlignmentAnchor, AlignmentCriteria, AlignmentElement, AlignmentType, CurveWidening, OffsetParameters, OffsetRegion, WideningTransition, AlignmentElementKind, AlignmentPiece, AlignmentReference, BestFitPoint, DesignSpeed, GeometryPoint, SpiralShape,
    StationEquation, CriticalStationData, SuperelevationCurveData, SuperelevationView, KeyValue};
pub use cogo::{CogoPoint, LabelTextOverride, PointGroupClassification, PointGroupOverrides, PointOverrides, PropertyValue, UserProperty};
pub use create::{set_surface_elevation_ranges, MAX_ELEVATION_RANGES, set_surface_contour_intervals, set_surface_style, set_surface_style_shown, set_surface_elevations_in_3d, surface_elevations_in_3d, surface_style, civil_style_named, CivilStyleKind, copy_style_from, duplicate_style, add_alignment_with_style, add_offset_alignment_with_style, add_profile_with_style, add_assembly_with_style, copy_assembly, add_corridor_with_style, dissolve_parcel_union, lot_line_pieces, parcel_at, remove_lot_line_piece, set_lot_line, lot_line_attachment, union_parcels, LotLinePiece, add_segment_table, add_dem_grid_surface, dem_grid, add_empty_grid_surface, set_subassembly_cells, SubassemblyUpdate, add_grid_volume_surface, add_tin_volume_surface, add_empty_tin_surface, add_tin_surface_with, add_assembly, add_pkt_subassembly, add_pkt_subassembly_on, PktSource, add_alignment, add_alignment_with_curves, add_alignment_with_curves_at, add_offset_alignment, add_offset_alignment_with_widenings, Widening, add_alignment_of_kind, add_design_speeds, add_station_equations, add_superelevation, CriticalStation, CriticalStationKind, SuperelevationCurve, AlignmentKind, VertexCurve, add_corridor, add_corridor_with, set_built_corridor, set_corridor_definition, CorridorBuild, CorridorLine, set_corridor_region_stations, add_cogo_point, create_cogo_point, point_creation_layer, point_creation_settings, set_point_creation_settings, PointCreationSettings, transformation_applied, add_station_offset_label, add_anchored_station_offset_label, add_alignment_single_label, set_station_offset_label, set_alignment_single_label, remove_station_offset_label, remove_alignment_single_label, StationOffsetLabelCreate, AnchoredStationOffsetLabelCreate, StationOffsetLabelUpdate, AlignmentSingleLabelCreate, AlignmentSingleLabelUpdate, AlignmentSingleLabelKind, ambient_precision, AmbientPrecision, weed_settings, WeedSettings, NO_ELEVATION, add_intersection, set_intersection_description, add_point_group, add_point_group_query, add_profile, add_profile_entities, add_profile_with_curves, add_static_profile, set_profile_pvis, add_surface_profile, add_surface_profile_with_chain, ProfileEntity, VerticalCurve, add_profile_view, add_profile_view_with_bands, add_profile_view_with_range, BandKind, BandStagger, ProfileViewBand, set_profile_view_band, set_profile_view_name, set_profile_view_style, set_profile_view_style_vertical_exaggeration, ProfileViewBandUpdate, add_sample_line, add_sample_line_through, add_sample_line_group, add_sections, set_sample_line_stations, SampleLineUpdate, add_survey_figure, add_survey_figure_curved, add_mass_haul_line, mass_haul_balance_points, set_mass_haul_balance_points, add_section_view, add_offset_elevation_label, add_section_view_depth_label, add_site, add_alignment_on_site, set_site_name, set_site_description, site_settings, set_site_settings, SiteSettings, add_feature_line, add_feature_line_from, FeatureLineOrigin, add_parcel, add_parcel_meeting, add_parcel_drawn_rings, add_parcel_segment_record, DrawnRing, add_parcel_without_segment, parcel_name, PARCEL_STYLE_NAME, PARCEL_NUMBER, add_feature_line_vertices, add_feature_line_with, add_closed_feature_line, feature_line_closed, FeatureLineStyle, FeatureLineVertex, add_tin_surface, cogo_points, ensure_civil, feature_line_vertices, remove_cogo_point, set_cogo_point, set_cogo_point_name, set_cogo_point_names, set_cogo_point_positions, set_point_group, set_point_group_draw_order, set_point_group_overrides, set_point_group_query, set_point_group_styles, point_group_query, Comparison, PointAttribute, PointQuery, QueryConstant, QueryExpression, add_lot_line, add_lot_line_with, add_empty_lot_line, add_parcel_style, set_parcel_style_created_by, set_parcel_style_info, parcel_style_info, StyleInfo, add_new_parcel_style, parcel_style_settings, set_parcel_style_settings, marker_style_settings, set_marker_style_settings, add_new_marker_style, MarkerShape, MarkerStyleSettings, ParcelStyleComponent, ParcelStyleHatch, ParcelStyleSettings, NEW_PARCEL_NAME_TEMPLATE, renumber_parcels, set_parcel_name, LotLineOptions, site_geometry, SiteGeometry, parcel_style_choices, ParcelStyleChoices, add_pipe, add_pipe_network, add_pipe_of_family, add_structure, add_structure_of_family, connect_pipe, set_network_part_name, network_part_families, set_structure_values, StructureValuesUpdate, set_pipe_values, PipeValuesUpdate, set_pipe_slope, PipeSlope, set_pipe_part_size, set_structure_part_size, add_pressure_appurtenance, add_pressure_arc_pipe, add_pressure_cross, add_pressure_fitting, add_pressure_network, add_pressure_part, add_pressure_pipe, add_pressure_pipe_of_size, add_pressure_tee, connect_pressure_parts, pressure_part_descriptions, add_profile_view_style, add_profile_view_with_style, add_offset_profile, add_section_view_group, add_profile_view_style_with, set_feature_line_vertices, set_cogo_point_label_style, add_label_style, add_point_label_style, add_new_label_style, NewLabelKind, label_style, set_label_style, remove_label_style, LabelStyle, add_intersection_with, add_intersection_with_curb_returns, IntersectionOffsets, CURB_RETURN_MARGIN, add_curb_return, add_curb_return_with, add_curb_return_with_profile, CurbReturnProfile, CurbReturnCurve, add_point_choice_property, add_point_property, add_point_property_classification, point_properties, set_cogo_point_property, add_pipe_of_size, network_pipe_sizes, add_structure_of_size, network_structure_size_fields, StructureSizeChoice, add_intersection_with_curb_return_profiles, CurbReturnProfiles, add_section_data_band_label_group, add_section_grade_break_label_group, add_pipe_label, add_structure_label, add_spanning_pipe_label, add_pipe_profile_label, add_structure_profile_label, set_network_label_style, add_alignment_label_group, add_alignment_label_group_with_raw_run, add_alignment_label_group_with_record, AlignmentGroupLabel, AlignmentLabelGroup, AlignmentLabelGroupKind, LabelKeyValue, LabelOverrideProperty, LabelOverrideValue, set_alignment_label_group, remove_alignment_label_group, AlignmentLabelGroupUpdate, AlignmentUpdateLabel, auto_feature_line_vertices, auto_corridor_feature_line_vertices, add_tin_surface_with_hidden, add_tin_surface_hidden, add_tin_surface_boundary, add_tin_surface_breakline, add_tin_surface_edit, add_tin_surface_point_file, add_tin_surface_copy, add_tin_volume_surface_bounded, VolumeBoundary, add_tin_surface_composite, rebuild_surfaces_pasting, rebuild_tin_surface, set_tin_surface_definitions, set_tin_surface_stored_triangles, add_tin_surface_merged, MergeKeep, set_surface_engine, GridNodes, Overlay, SurfaceEngine, Triangulation, add_tin_surface_from_triangles, add_tin_surface_with_properties, add_tin_surface_with_crossing, name_counter, set_name_counter, SURFACE_NAMES, object_layer, command_surface_style, default_surface_style, SurfaceProperties, add_alignment_with_best_fit_regression, BestFitRegression, set_parcel_area_label_position, remove_parcel_area_label, add_parcel_area_label, add_parcel_segment_label, write_feature_style_root, parcel_info, set_parcel_info, ParcelInfo, parcel_properties, set_parcel_properties, ParcelProperties, set_valignment_label_group, remove_valignment_label_group, set_valignment_minor_station_interval, ValignmentLabelGroupKind, ValignmentLabelGroupUpdate, set_band_section_label_group, remove_band_section_label_group, BandSectionLabelGroupKind, BandSectionLabelGroupUpdate, LabelGroupSettingsEdit, set_network_label, remove_network_label, NetworkLabelUpdate, add_corridor_feature_line, CorridorFeatureLineCarry, add_corridor_feature_lines_in_site, CorridorFeatureLineSite, CorridorFeatureLineEntry, set_section_view_depth_label, remove_offset_elevation_label, set_offset_elevation_label_values, set_offset_elevation_label_style, remove_section_view_depth_label, SectionViewDepthLabelUpdate, add_vertical_geometry_band_label_group, add_catchment_area_label, NewCatchmentAreaLabel, add_surface_slope_label, add_spot_elevation_label, add_section_offset_label_group, add_section_minor_offset_label_group, add_section_segment_label_group, add_section_corridor_point_group, remove_section_label, remove_section_label_group, set_section_label_override, set_section_corridor_point_group_style, SectionLabelGroupKind, drag_catchment_area_label, flip_catchment_area_label, remove_catchment_area_label, set_catchment_area_label_text_override, set_catchment_name, add_catchment, remove_cogo_point_label,
    add_section_gradebreak_labels, GradeBreakLabels, default_gradebreak_class_run,
    set_surface_watershed_label_style,
    stormwater_component_versions, stormwater_model_context, stormwater_schema_root,
    StormWaterComponentContext, StormWaterComponentVersions, StormWaterModelContext,
    add_new_grading_style, grading_style_settings, set_grading_style_settings, GradingStyleSettings, NEW_GRADING_STYLE,
    feature_line_breaks, site_grading_faces, site_grading_styles, site_gradings, SiteGrading,
    add_basic_analysis_parameters, add_depth_area_volume_table, add_volume_geometry_component, attach_mesh_data_schema, attach_pond_native_records, attach_stage_storage_design_table, add_connection_component, add_drainage_connector,
    add_identity_component, add_outlet_details, attach_component_versions,
    attach_extension_dictionary, attach_schema_root, set_connection_connector, add_valignment_curve_label_group, CurveKind, CurveLabelGroup, ClassRun, default_class_run, PviLabelGroup, add_valignment_pvi_label_group, default_pvi_class_run, add_valignment_entity_label_group, set_valignment_entity_label_group_anchor, EntityLabelGroup, EntityLabelKind, add_valignment_station_label_group, StationLabelGroup, StationLabelGroupKind, add_general_segment_label, add_general_segment_note, GeneralSegmentPosition, add_view_frame_label_group, add_match_line_label_group, set_general_segment_label_position, remove_general_segment_label, remove_spot_elevation_label, remove_surface_slope_label, set_spot_elevation_label_position, set_surface_slope_label_position,
    alignment_style, profile_style, set_alignment_style, set_profile_style, civil_styles, set_style_display, style_display, StyleComponentEdit, StyleDisplay, StyleDisplayEdit,
};
pub use corridor::{AppliedSubassembly, CorridorBaseline, CorridorBoundary, CorridorLink, CorridorPoint, CorridorSection, CorridorShape, CorridorDefinition, CorridorRegion, CorridorSurfaceDefinition, CurveStations, RegionFrequency, RegionTarget, TargetCurveStations, TargetKind};
pub use grading::{CriteriaValue, GradingCriteria, GradingEntity, GradingGroup, GradingGroupRecord, GradingGroupSettings, GradingGroupTree};
pub use intersection::IntersectionLayout;
pub use labels::{parse_format, property, LabelDimensionAnchor, LabelPart, LabelText, LabelGroupRecord, LabelGroupSettings, LabelGroupLabel, LabelNode, LabelProperty, LabelOverride, LabelOverrideBlock, LabelValue, GeometryPointRef, AlignmentElementLabel, StationOffsetAnchor, StationOffsetLabel, AlignmentSpiralLabel, AlignmentPiLabel, LabelGroupRange};
pub use section_labels::{SectionCorridorPointGroup, SectionCorridorPointLabel, SectionLabelSettings, SectionMinorOffsetLabel, SectionMinorOffsetLabelGroup, SectionOffsetLabel, SectionOffsetLabelGroup, SectionOffsetPosition, SectionSegmentLabel, SectionSegmentLabelGroup};
pub use section_bands::{BandKeyValue, SectionDataBandGroup, SectionDataBandLabel};
pub use section_grade_breaks::{SectionGradeBreakGroup, SectionGradeBreakLabel};
pub use offset_labels::OffsetElevationLabel;
pub use plan_prod_labels::{MatchLineLabelGroup, PipeNetworkBandGroup, ViewFrameLabelGroup};
pub use depth_labels::SectionViewDepthLabel;
pub use catchment_labels::CatchmentAreaLabel;
pub use catchments::Catchment;
pub use net_labels::{NetworkLabelKind, NetworkPartLabel};
pub use surface_labels::{SurfaceLabel, SurfaceLabelKind};
pub use label_style::{LabelArrowComponent, LabelBlockComponent, LabelBorder, LabelDraggedState, LabelIteratorComponent, LabelLeader, LabelLineComponent, LabelStyleSettings, LabelTextComponent, LabelTickComponent};
pub use network::{NetworkFields, NetworkPreviewPoint, PartField, PressurePipe, PressurePort};
pub use parameters::{Parameter, ParameterValue};
pub use profile::{CurveMinimumK, OffsetProfile, ProfileCriteria, ProfileForm, ProfileHeader, ProfileLocking, ProfilePiece, ProfileViewBandRow, ProfileViewBody, ProfileViewFrame, Pvi, StoredProfileDefinition, StoredProfileEntity};
pub use parcel_segments::{ParcelEntry, ParcelSegmentGeometry};
pub use segment_labels::{
    GeneralSegmentAttached, GeneralSegmentBody, GeneralSegmentFigureAttached, GeneralSegmentScaffold, ParcelSegmentLabelPlace, SegmentLabel, SegmentLabelKind, SegmentTable,
};
pub use sample_lines::{SampleLines, SampleLineVertices, SectionViewGroupPlot};
pub use section::{MassHaulViewFrame, SectionGeometry, SectionViewFrame};
pub use style::{DisplayComponent, Marker, ProfileViewAxisStyle, ProfileViewAxisTitle, ProfileViewGrid, ProfileViewGridLines, ProfileViewStyleSettings, ProfileViewTicks, ProfileViewTitle, ViewAxes, ViewAxis, ViewDirection};
pub use subassembly::{AssemblyLayout, Attachment, SubassemblyShape};
pub use survey::{SurveyFigure, SurveyFigureGeometry, SvFigureCurveCache};
pub use view_frames::{MatchLine, MatchLineGeometry, SectionSheetFrame, SheetGeometry, ViewFrame, ViewFrameGeometry};
pub use topology::{ContainerFrame, ElementHead, FeatureStyleRoot, LotLineAttachment, Topology, TopologyVertex};
pub use grid::{grid_file_member, ElevationLimits, GridColumn, GridSurface, FILE_NODES};
pub use tin::{TinBoundaryType, TinBreaklineType, TinCrossingElevation, TinDefinition, TinElevationRange, TinLines, TinOperation, TinSurface, TinTriangle, TinVertex};

use super::{ToolsetEntity, ToolsetObject};
pub(crate) use network::connector_count as network_connector_count;
pub(crate) use network::{bd_at_span, pipe_slots, structure_slots, StructureSlots};
pub(crate) use network::raw_at_span;
pub(crate) use bits::Bits;
use crate::types::Vector2;

/// What a Civil 3D entity is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CivilKind {
    Alignment,
    /// Vertical alignment (profile) along an alignment.
    Profile,
    ProfileView,
    TinSurface,
    /// Grid surface: an empty grid, a DEM grid or a grid volume surface.
    GridSurface,
    Corridor,
    Assembly,
    Subassembly,
    Parcel,
    SampleLineGroup,
    /// Label group or single label attached to another Civil 3D object.
    Label,
    /// A Civil 3D entity this crate does not give a narrower name.
    Other,
}

/// What a Civil 3D dictionary object is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CivilObjectKind {
    /// Object style (alignment style, surface style, profile view style, ...).
    Style,
    /// Label, text component, or table style.
    LabelStyle,
    /// Display representation of an entity class.
    DisplayRepresentation,
    /// Settings tree node.
    Settings,
    /// Fixed or floating profile geometry element owned by a profile.
    ProfileElement,
    Other,
}

/// The surface style settings key that carries the watershed label-style
/// reference (`AECC_SURFACE_STYLE`, the application's
/// `SurfaceWatershedStyle.LabelStyleId`; a reference key, type `0x0F`).
pub const WATERSHED_LABEL_STYLE_KEY: u32 = 0x0F00_B44D;

/// DXF names of the Civil 3D entities with the C++ class registered for each.
pub const ENTITY_CLASSES: &[(&str, &str, CivilKind)] = &[
    ("AECC_ALIGNMENT", "AeccDbAlignment", CivilKind::Alignment),
    ("AECC_PROFILE", "AeccDbVAlignment", CivilKind::Profile),
    ("AECC_PROFILE_VIEW", "AeccDbGraphProfile", CivilKind::ProfileView),
    ("AECC_TIN_SURFACE", "AeccDbSurfaceTin", CivilKind::TinSurface),
    ("AECC_GRID_SURFACE", "AeccDbSurfaceGrid", CivilKind::GridSurface),
    ("AECC_CORRIDOR", "AeccDbCorridor", CivilKind::Corridor),
    ("AECC_ASSEMBLY", "AeccDbAssembly", CivilKind::Assembly),
    ("AECC_SUBASSEMBLY", "AeccDbSubassembly", CivilKind::Subassembly),
    ("AECC_PARCEL", "AeccDbFace", CivilKind::Parcel),
    (
        "AECC_SAMPLE_LINE_GROUP",
        "AeccDbSampleLineGroup",
        CivilKind::SampleLineGroup,
    ),
    (
        "AECC_ALIGNMENT_STATION_LABEL_GROUP",
        "AeccDbAlignmentStationLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP",
        "AeccDbAlignmentMinorStationLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP",
        "AeccDbAlignmentGeomPointLabeling",
        CivilKind::Label,
    ),
    ("AECC_PROFILE_PROJECTION_LABEL", "AeccDbProfileProjectionLabel", CivilKind::Label),
    ("AECC_PROFILE_VIEW_DEPTH_LABEL", "AeccDbProfileViewDepthLabel", CivilKind::Label),
    ("AECC_HORIZONTALGEOMETRYBAND_LABELGROUP", "AeccDbHorizontalGeometryBandLabeling", CivilKind::Label),
    ("AECC_VERTICALGEOMETRYBAND_LABELGROUP", "AeccDbVerticalGeometryBandLabeling", CivilKind::Label),
    ("AECC_SUPERELEVATIONBAND_LABELGROUP", "AeccDbSuperElevationBandLabeling", CivilKind::Label),
    ("AECC_ALIGNMENT_STAEQU_LABEL_GROUP", "AeccDbAlignmentStaEquLabeling", CivilKind::Label),
    ("AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP", "AeccDbAlignmentDesignSpeedLabeling", CivilKind::Label),
    ("AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP", "AeccDbAlignmentSuperelevationLabeling", CivilKind::Label),
    ("AECC_ALIGNMENT_VAGEOMPOINT_LABELING", "AeccDbAlignmentVAGeomPointLabeling", CivilKind::Label),
    ("AECC_ALIGNMENT_CANT_LABEL_GROUP", "AeccDbAlignmentCantLabeling", CivilKind::Label),
    (
        "AECC_ALIGNMENT_TANGENT_LABEL",
        "AeccDbAlignmentTangentLabel",
        CivilKind::Label,
    ),
    (
        "AECC_ALIGNMENT_CURVE_LABEL",
        "AeccDbAlignmentCurveLabel",
        CivilKind::Label,
    ),
    (
        "AECC_ALIGNMENT_SPIRAL_LABEL",
        "AeccDbAlignmentSpiralLabel",
        CivilKind::Label,
    ),
    (
        "AECC_ALIGNMENT_PI_LABEL",
        "AeccDbAlignmentPILabel",
        CivilKind::Label,
    ),
    (
        "AECC_ALIGNMENT_INDEXED_PI_LABEL",
        "AeccDbAlignmentIndexedPILabel",
        CivilKind::Label,
    ),
    (
        "AECC_STATION_OFFSET_LABEL",
        "AeccDbStaOffsetLabel",
        CivilKind::Label,
    ),
    (
        "AECC_PROFILEDATABAND_LABELGROUP",
        "AeccDbProfileDataBandLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_MATCHLINE_LABEL_GROUP",
        "AeccDbMatchLineLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_VIEWFRAME_LABEL_GROUP",
        "AeccDbViewFrameLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SECTIONALDTABAND_LABELGROUP",
        "AeccDbSectionalDataBandLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_PIPENETWORKBAND_LABELGROUP",
        "AeccDbPipeNetworkBandLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_VALIGNMENT_LINE_LABEL_GROUP",
        "AeccDbVAlignmentLineLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_VALIGNMENT_PVI_LABEL_GROUP",
        "AeccDbVAlignmentPVILabeling",
        CivilKind::Label,
    ),
    (
        "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP",
        "AeccDbVAlignmentSagCurveLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP",
        "AeccDbVAlignmentCrestCurveLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_VALIGNMENT_STATION_LABEL_GROUP",
        "AeccDbVAlignmentStationLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP",
        "AeccDbVAlignmentMinorStationLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP",
        "AeccDbVAlignmentHAGeomPointLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SAMPLELINE_LABELING",
        "AeccDbSampleLineLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SURFACE_CONTOUR_LABEL_GROUP",
        "AeccDbSurfaceContourLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SECTIONDATABAND_LABELGROUP",
        "AeccDbSectionDataBandLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SECTION_GRADEBREAK_LABEL_GROUP",
        "AeccDbSectionGradeBreakLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SECTION_OFFSET_LABEL_GROUP",
        "AeccDbSectionOffsetLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP",
        "AeccDbSectionMinorOffsetLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SECTION_SEGMENT_LABEL_GROUP",
        "AeccDbSectionSegmentLabeling",
        CivilKind::Label,
    ),
    (
        "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP",
        "AeccDbSectionCorridorPointLabeling",
        CivilKind::Label,
    ),
    ("AECC_OFFSET_ELEVATION_LABEL", "AeccDbOffsetElevLabel", CivilKind::Label),
    ("AECC_SECTION_VIEW_DEPTH_LABEL", "AeccDbSectionViewDepthLabel", CivilKind::Label),
    (
        "AECC_STATION_ELEVATION_LABEL",
        "AeccDbStaElevLabel",
        CivilKind::Label,
    ),
    (
        "AECC_PARCEL_SEGMENT_LABEL",
        "AeccDbParcelSegmentLabel",
        CivilKind::Label,
    ),
    (
        "AECC_GENERAL_SEGMENT_LABEL",
        "AeccDbGeneralLabel",
        CivilKind::Label,
    ),
    (
        "AECC_PIPE_LABEL",
        "AeccDbPipeLabel",
        CivilKind::Label,
    ),
    (
        "AECC_STRUCTURE_LABEL",
        "AeccDbStructureLabel",
        CivilKind::Label,
    ),
    (
        "AECC_PIPE_PROFILE_LABEL",
        "AeccDbPipeProfileLabel",
        CivilKind::Label,
    ),
    (
        "AECC_STRUCTURE_PROFILE_LABEL",
        "AeccDbStructureProfileLabel",
        CivilKind::Label,
    ),
    (
        "AECC_PIPE_SECTION_LABEL",
        "AeccDbPipeSectionLabel",
        CivilKind::Label,
    ),
    (
        "AECC_SPANNING_PIPE_LABEL",
        "AeccDbSpanningPipeLabel",
        CivilKind::Label,
    ),
    (
        "AECC_PARCEL_SEGMENT_TABLE",
        "AeccDbParcelSegmentTable",
        CivilKind::Label,
    ),
    (
        "AECC_LEGEND_TABLE",
        "AeccDbLegendScheduleTable",
        CivilKind::Label,
    ),
    (
        "AECC_ALIGNMENT_TABLE",
        "AeccDbAlignmentTable",
        CivilKind::Label,
    ),
    (
        "AECC_PIPE_STRUCTURE_TABLE",
        "AeccDbPipeAndStructureTable",
        CivilKind::Label,
    ),
    (
        "AECC_PRESSURE_PART_TABLE",
        "AeccDbPressurePartTable",
        CivilKind::Label,
    ),
    (
        "AECC_CATCHMENTAREA_LABEL",
        "AeccDbCatchmentAreaLabel",
        CivilKind::Label,
    ),
    (
        "AECC_FLOWPATH_LABEL",
        "AeccDbFlowSegmentLabel",
        CivilKind::Label,
    ),
    (
        "AECC_CATCHMENT",
        "AeccDbCatchmentArea",
        CivilKind::Other,
    ),
    (
        "AECC_SURFACE_SLOPE_LABEL",
        "AeccDbSurfaceSlopeLabel",
        CivilKind::Label,
    ),
    (
        "AECC_SURFACE_ELEVATION_LABEL",
        "AeccDbSurfaceElevLabel",
        CivilKind::Label,
    ),
];

/// Whether `dxf_name` is a Civil 3D class.
pub fn is_civil_name(dxf_name: &str) -> bool {
    dxf_name
        .trim()
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("AECC_"))
}

/// Entity kind for a Civil 3D DXF name. Unlisted `AECC_*` entities are
/// [`CivilKind::Other`]; non-Civil names return `None`.
pub fn kind_of(dxf_name: &str) -> Option<CivilKind> {
    if !is_civil_name(dxf_name) {
        return None;
    }
    let upper = dxf_name.trim().to_ascii_uppercase();
    Some(
        ENTITY_CLASSES
            .iter()
            .find(|(name, _, _)| *name == upper)
            .map_or(CivilKind::Other, |(_, _, kind)| *kind),
    )
}

/// C++ class name registered for a known Civil 3D entity.
pub fn cpp_class_name(dxf_name: &str) -> Option<&'static str> {
    let upper = dxf_name.trim().to_ascii_uppercase();
    ENTITY_CLASSES
        .iter()
        .find(|(name, _, _)| *name == upper)
        .map(|(_, cpp, _)| *cpp)
}

/// Object kind for a Civil 3D dictionary-object DXF name; `None` for
/// non-Civil names.
pub fn object_kind_of(dxf_name: &str) -> Option<CivilObjectKind> {
    if !is_civil_name(dxf_name) {
        return None;
    }
    let name = dxf_name.trim().to_ascii_uppercase();
    let kind = if name.starts_with("AECC_DISP_REP_") {
        CivilObjectKind::DisplayRepresentation
    } else if name.starts_with("AECC_DB_FIXED_") || name.starts_with("AECC_DB_FLOAT_") {
        CivilObjectKind::ProfileElement
    } else if name.ends_with("SETTINGS_NODE") {
        CivilObjectKind::Settings
    } else if name.starts_with("AECC_LABEL_") || name.ends_with("_TABLE_STYLE") {
        CivilObjectKind::LabelStyle
    } else if name.contains("_STYLE") && name != "AECC_FEATURE_STYLE" {
        // (AECC_FEATURE_STYLE is a site container, no display components.)
        CivilObjectKind::Style
    } else {
        CivilObjectKind::Other
    };
    Some(kind)
}

impl ToolsetEntity {
    /// Civil 3D kind of this entity, `None` for Arch entities.
    pub fn civil_kind(&self) -> Option<CivilKind> {
        kind_of(&self.dxf_name)
    }

    /// The triangulation a TIN surface's snapshot keeps; `None` without a
    /// snapshot. A snapshot of a surface with no triangulation decodes as a
    /// corner-only [`TinSurface`] (four vertices, no triangles).
    pub fn tin_snapshot(&self) -> Option<TinSurface> {
        if self.civil_kind() != Some(CivilKind::TinSurface) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        tin::snapshot(data, start, end)
    }

    /// Triangulation stored by a Civil 3D TIN surface.
    ///
    /// `None` for other classes. A surface the application has not built
    /// keeps only its shell (the four bounding corners, no triangles —
    /// `Surface-2.dwg` "EG"); it decodes as a [`TinSurface`] with four
    /// vertices and no triangles, not as `None`.
    pub fn tin_surface(&self) -> Option<TinSurface> {
        if self.civil_kind() != Some(CivilKind::TinSurface) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        tin::find(data, start, end)
    }

    /// The grid a Civil 3D grid surface stores (an empty grid, a DEM grid or
    /// a grid volume surface); `None` for other classes. See
    /// [`GridSurface`].
    pub fn grid_surface(&self) -> Option<GridSurface> {
        if self.civil_kind() != Some(CivilKind::GridSurface) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        grid::find(data, start, end)
    }

    /// A grid surface whose nodes are kept in a file beside the drawing:
    /// the file's name after the drawing's (`_<handle>.grs`).
    pub fn grid_surface_file(&self) -> Option<String> {
        if self.civil_kind() != Some(CivilKind::GridSurface) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        grid::in_file(data, start, end).then(|| self.decode().strings.into_iter().rev().find(|s| s.ends_with(".grs"))).flatten()
    }

    /// Whether a surface (TIN or grid) is drawn with less detail: the
    /// choice the application asks for when a drawing with large surfaces
    /// opens, kept in the record's header. `None` for other classes or a
    /// header this does not read.
    pub fn surface_less_detail(&self) -> Option<bool> {
        let at = self.less_detail_bit()?;
        let data = self.raw_dwg_data.as_deref()?;
        Some(Bits::new(data, at, at + 8).bits_value(8)? != 0)
    }

    /// Sets the less detail choice in place; `false` when the record has
    /// no such header.
    pub fn set_surface_less_detail(&mut self, on: bool) -> bool {
        let Some(at) = self.less_detail_bit() else { return false };
        let Some(data) = self.raw_dwg_data.as_mut() else { return false };
        for k in 0..8 {
            let (byte, mask) = ((at + k) / 8, 0x80u8 >> ((at + k) % 8));
            match on && k == 7 {
                true => data[byte] |= mask,
                false => data[byte] &= !mask,
            }
        }
        true
    }

    /// Bit position of the less detail byte. The class body opens with
    /// BL 80, two bits, BL 0x1554C73D, BL 0x087C1120, BL 5 and the count of
    /// keyed values, each a BL key and a value whose type the key's high
    /// byte gives (1 and 13 a BL, 2 a BD, 3 a byte); the switch is key
    /// 0x03001093. Measured: the application may store the keys in another
    /// order.
    fn less_detail_bit(&self) -> Option<usize> {
        if !matches!(self.civil_kind(), Some(CivilKind::TinSurface | CivilKind::GridSurface)) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let mut b = Bits::new(data, start, end);
        (b.bit_long()? == 80).then_some(())?;
        b.skip(2)?;
        for want in [0x1554_C73D, 0x087C_1120, 5] {
            (b.bit_long()? == want).then_some(())?;
        }
        for _ in 0..b.bit_long()? {
            let key = b.bit_long()?;
            if key == 0x0300_1093 {
                return Some(b.pos);
            }
            match key >> 24 {
                1 | 13 => drop(b.bit_long()?),
                2 => drop(b.bit_double()?),
                3 => b.skip(8)?,
                _ => return None,
            }
        }
        None
    }

    /// The grid of a surface whose nodes are kept in a file, from the
    /// file's member (`grs`, unzipped).
    pub fn grid_surface_from_file(&self, grs: &[u8]) -> Option<GridSurface> {
        if self.civil_kind() != Some(CivilKind::GridSurface) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        grid::from_file(data, start, end, grs)
    }

    /// The surface's name: the first non-empty string after the
    /// definitions' texts. The application stores a created-by name before
    /// them (2027 samples: "", "", "leightkadmin", then the definitions'
    /// names, two texts per elevation analysis range, the surface's name
    /// and its description — `Surface-2.dwg`'s empty shell reads "EG");
    /// records this crate writes keep the name
    /// right after the texts, so it is read there as a fallback. A record
    /// whose definitions this grammar does not read names `None` — its
    /// text boundary is unknown. A compact TIN data reference can supply its
    /// local name when both DWG filenames and the source name agree.
    pub fn surface_name(&self) -> Option<String> {
        let grid = match self.civil_kind() {
            Some(CivilKind::TinSurface) => false,
            Some(CivilKind::GridSurface) => true,
            _ => return None,
        };
        let (data, start, end) = self.main_stream()?;
        let strings = self.decode().strings;
        if !grid {
            if let Some(name) = tin::compact_reference_name(&strings) {
                return Some(name.to_owned());
            }
        }
        let found = if grid {
            let mut bits = Bits::new(data, tin::definitions_at(data, start, end)?, end);
            Some(grid::definitions(&mut bits)?)
        } else {
            tin::definitions(data, start, end)
        };
        let texts = match found {
            Some(d) => d.list.iter().map(TinDefinition::text_count).sum::<usize>() + 2 * d.ranges.len(),
            None => match tin::definitions_count(data, start, end) {
                None => 0,
                Some(_) => return None,
            },
        };
        // The stream ends with the name, the description and one empty
        // text; without a created-by name it runs exactly that long (the
        // records this crate writes and the application's own surfaces made
        // without a creator, `Surface1` / `Description`).
        if strings.len() == 2 + texts + 3 {
            return strings.get(2 + texts).filter(|s| !s.is_empty()).cloned();
        }
        strings
            .get(3 + texts)
            .filter(|s| !s.is_empty())
            .cloned()
            .or_else(|| strings.get(2 + texts).filter(|s| !s.is_empty()).cloned())
    }

    /// Definitions of a TIN surface in build order, with their
    /// texts (before the surface name) and source objects (the references
    /// after the hard owner), and whether the surface
    /// rebuilds itself when a source changes.
    ///
    /// The two layouts' text streams differ in one slot: the application
    /// keeps a created-by name between the two empty strings and the
    /// definitions' texts, records this crate writes start the texts
    /// right there. Which layout a record keeps follows from its own
    /// lengths — the stream runs the two empty strings, the created-by
    /// name (application only), the definitions' texts, two texts per
    /// elevation range, the surface's name, its description and one empty
    /// string, and the definitions' text need is known from their kinds.
    /// A record of neither length keeps an unmapped stream: `None` rather
    /// than a guessed boundary — unless its definitions keep no texts, when
    /// no boundary is needed (the Civil 2013 surfaces, whose leading texts
    /// also hold the source drawing's path).
    ///
    /// A grid surface's definitions read the same way (a DEM file, a grid
    /// volume's comparison; none for an empty grid).
    pub fn tin_definitions(&self) -> Option<(Vec<TinDefinition>, bool)> {
        self.tin_definitions_of().map(|(_, _, auto_rebuild, list)| (list, auto_rebuild))
    }

    /// [`ToolsetEntity::tin_definitions`] with the record's own shape:
    /// which of the three definitions-head forms the block was read
    /// through, its elevation-range count, the filled definitions and
    /// whether the surface rebuilds itself.
    fn tin_definitions_of(&self) -> Option<(tin::DefinitionsForm, usize, bool, Vec<TinDefinition>)> {
        let (data, start, end) = self.main_stream()?;
        let found = match self.civil_kind() {
            Some(CivilKind::TinSurface) => tin::definitions(data, start, end)?,
            Some(CivilKind::GridSurface) => grid::definitions(&mut Bits::new(data, tin::definitions_at(data, start, end)?, end))?,
            _ => return None,
        };
        let strings = self.decode().strings;
        let refs = self.typed_handles();
        let need = found.list.iter().map(TinDefinition::text_count).sum::<usize>() + 2 * found.ranges.len();
        let mut text = if strings.len() == 3 + need + 3 {
            3
        } else if strings.len() == 2 + need + 3 || need == 0 {
            2
        } else {
            return None;
        };
        let mut source = refs.iter().position(|r| r.1 == 3)? + 1;
        let mut list = found.list;
        for d in &mut list {
            let n = d.text_count();
            d.texts = strings.get(text..text + n)?.to_vec();
            text += n;
            let n = d.source_count();
            d.sources = refs.get(source..source + n)?.iter().map(|r| r.0).collect();
            source += n;
        }
        Some((found.form, found.ranges.len(), found.auto_rebuild, list))
    }

    /// The elevation analysis ranges of a TIN or grid surface, in the
    /// order the surface keeps them; empty when its analysis was never run.
    pub fn tin_elevation_ranges(&self) -> Option<Vec<TinElevationRange>> {
        let (data, start, end) = self.main_stream()?;
        let found = match self.civil_kind() {
            Some(CivilKind::TinSurface) => tin::definitions(data, start, end)?,
            Some(CivilKind::GridSurface) => grid::definitions(&mut Bits::new(data, tin::definitions_at(data, start, end)?, end))?,
            _ => return None,
        };
        Some(found.ranges)
    }

    /// Design elements of a Civil 3D alignment.
    pub fn alignment_elements(&self) -> Option<Vec<AlignmentElement>> {
        if self.civil_kind() != Some(CivilKind::Alignment) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let mut elements = alignment::elements(data, start, end);
        // A record of a kind this crate does not know that no known element
        // links to is a stray header read as a record.
        let known_links: Vec<i16> = elements
            .iter()
            .filter(|e| !matches!(e.kind, AlignmentElementKind::Other { .. }))
            .flat_map(|e| [e.previous, e.next])
            .collect();
        elements.retain(|e| !matches!(e.kind, AlignmentElementKind::Other { .. }) || known_links.contains(&e.id));
        Some(elements)
    }

    /// Solved centerline of a Civil 3D alignment, one polyline per run of
    /// elements this crate can solve.
    pub fn alignment_polylines(&self) -> Vec<Vec<Vector2>> {
        self.alignment_elements()
            .map(|elements| alignment::polylines(&elements))
            .unwrap_or_default()
    }

    /// Solved lines, curves and spirals of a Civil 3D alignment, each with
    /// its points.
    pub fn alignment_pieces(&self) -> Vec<(AlignmentPiece, Vec<Vector2>)> {
        self.alignment_elements()
            .map(|elements| alignment::pieces_by_kind(&elements))
            .unwrap_or_default()
    }

    /// Solved pieces of a Civil 3D alignment with the signed curvature each
    /// curve was solved with (0 for lines and spirals).
    pub fn alignment_pieces_with_curvature(&self) -> Vec<(AlignmentPiece, f64, Vec<Vector2>)> {
        self.alignment_elements()
            .map(|elements| alignment::pieces_with_curvature(&elements))
            .unwrap_or_default()
    }

    /// Station ranges a Civil 3D alignment hides (its masking).
    pub fn alignment_masked_ranges(&self) -> Vec<(f64, f64)> {
        let Some(first) = self.alignment_start_station() else {
            return Vec::new();
        };
        let length: f64 = self
            .alignment_polylines()
            .first()
            .map(|run| run.windows(2).map(|w| w[0].distance(&w[1])).sum())
            .unwrap_or(0.0);
        self.main_stream()
            .map(|(data, start, end)| alignment::masked_ranges(data, start, end, first, first + length))
            .unwrap_or_default()
    }

    /// Station equations of a Civil 3D alignment, in station order; empty
    /// also when the table is not found (see [`Self::alignment_timing`]).
    pub fn alignment_station_equations(&self) -> Vec<StationEquation> {
        self.alignment_timing().unwrap_or_default().0
    }

    /// Design speeds of a Civil 3D alignment, in station order; empty also
    /// when the table is not found (see [`Self::alignment_timing`]).
    pub fn alignment_design_speeds(&self) -> Vec<DesignSpeed> {
        self.alignment_timing().unwrap_or_default().1
    }

    /// Station equations and design speeds together: `None` when the table
    /// holding them is not found in the record, `Some` with empty lists when
    /// it is found and stores none.
    pub fn alignment_timing(&self) -> Option<(Vec<StationEquation>, Vec<DesignSpeed>)> {
        let (first, last) = self.alignment_station_range()?;
        let (data, start, end) = self.main_stream()?;
        alignment::equations_and_speeds(data, start, end, first, last)
    }

    /// The superelevation curves of an alignment whose superelevation block
    /// has the plain form this crate writes (critical stations with their
    /// cross slopes, no curve settings); an empty list without a block,
    /// `None` for another form.
    pub fn alignment_superelevation(&self) -> Option<Vec<SuperelevationCurveData>> {
        let (first, last) = self.alignment_station_range()?;
        let (data, start, end) = self.main_stream()?;
        alignment::superelevation_curves(data, start, end, first, last)
    }

    /// [`Self::alignment_station_equations`] and
    /// [`Self::alignment_design_speeds`] with the identifiers of their
    /// anchors.
    #[expect(clippy::type_complexity, reason = "a tuple of results that its callers destructure at once")]
    pub(crate) fn alignment_timing_with_ids(&self) -> Option<(Vec<(StationEquation, [u8; 16])>, Vec<(DesignSpeed, [u8; 16])>)> {
        let (first, last) = self.alignment_station_range()?;
        let (data, start, end) = self.main_stream()?;
        alignment::equations_and_speeds_with_ids(data, start, end, first, last)
    }

    /// First and last station of the first solved run.
    fn alignment_station_range(&self) -> Option<(f64, f64)> {
        let first = self.alignment_start_station()?;
        let length: f64 = self
            .alignment_polylines()
            .first()
            .map(|run| run.windows(2).map(|w| w[0].distance(&w[1])).sum())
            .unwrap_or(0.0);
        Some((first, first + length))
    }

    /// Centerline, offset, curb return or miscellaneous, and the bit after
    /// the type in the main stream.
    fn alignment_type_at(&self) -> Option<(AlignmentType, usize)> {
        let (first, last) = self.alignment_station_range()?;
        let (data, start, end) = self.main_stream()?;
        alignment::alignment_type(data, start, end, first, last)
    }

    /// Design Criteria and Constraint Editing settings of an alignment.
    pub fn alignment_criteria(&self) -> Option<AlignmentCriteria> {
        if self.civil_kind() != Some(CivilKind::Alignment) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        alignment::criteria(data, start, end)
    }

    /// The design criteria file and the tables it names, as the Design
    /// Criteria tab shows them: file, minimum radius table, transition
    /// length table, attainment method. `None` without a criteria file.
    pub fn alignment_criteria_file(&self) -> Option<[String; 4]> {
        if self.civil_kind() != Some(CivilKind::Alignment) {
            return None;
        }
        let strings = self.decode().strings;
        // The file's path, then the same path under `<DATADIR>`, then the
        // three tables.
        let at = strings.iter().position(|s| s.contains("<DATADIR>"))?;
        let get = |i: usize| strings.get(i).cloned().unwrap_or_default();
        Some([get(at.checked_sub(1)?), get(at + 1), get(at + 2), get(at + 3)])
    }

    /// The design check set (`AECC_ALIGNMENT_DESIGN_CHECK_SET`) an
    /// alignment points to. Civil 3D sets it on save whether or not the
    /// check set is used. It is the last reference, before an offset's
    /// parent and a curb return's six input references.
    pub fn alignment_check_set(&self) -> Option<u64> {
        let after = match self.alignment_type()? {
            AlignmentType::Offset => 1,
            AlignmentType::CurbReturn => 6,
            _ => 0,
        };
        let handles = self.decode().handles;
        handles.len().checked_sub(after + 1).map(|i| handles[i]).filter(|h| *h != 0)
    }

    /// The parent alignment of an offset alignment (its last reference).
    pub fn alignment_offset_parent(&self) -> Option<u64> {
        (self.alignment_type()? == AlignmentType::Offset)
            .then(|| self.decode().handles.last().copied())
            .flatten()
            .filter(|h| *h != 0)
    }

    /// The two alignments a curb return connects: its last six references
    /// name them as A, A, B, B, A, B; an intersection's curb return names
    /// A, A's offset alignment, B, B's offset alignment and the
    /// intersection last (see [`Self::alignment_intersection_curb_return`]).
    pub fn alignment_connected_inputs(&self) -> Option<[u64; 2]> {
        if self.alignment_type()? != AlignmentType::CurbReturn {
            return None;
        }
        let handles = self.decode().handles;
        let tail = handles.get(handles.len().checked_sub(6)?..)?;
        if tail[0] == tail[1] && tail[2] == tail[3] && tail[4] == tail[0] && tail[5] == tail[2] {
            return Some([tail[0], tail[2]]);
        }
        self.alignment_intersection_curb_return().map(|(roads, _, _)| roads)
    }

    /// An intersection's curb return: its two roads, the offset alignments
    /// it runs along and the intersection (its last five references).
    pub fn alignment_intersection_curb_return(&self) -> Option<([u64; 2], [u64; 2], u64)> {
        if self.alignment_type()? != AlignmentType::CurbReturn {
            return None;
        }
        let handles = self.decode().handles;
        let tail = handles.get(handles.len().checked_sub(5)?..)?;
        (tail[0] != tail[1] && tail[2] != tail[3] && tail[4] != tail[0] && tail[4] != tail[2] && tail.iter().all(|h| *h != 0)).then(|| ([tail[0], tail[2]], [tail[1], tail[3]], tail[4]))
    }

    /// The JSON string a connected alignment keeps its curve settings in
    /// (`CurveType`, `CurveParameters`), and the layout string of an
    /// alignment whose spiral groups are kept as separate elements.
    pub fn alignment_layout_json(&self) -> Option<String> {
        if self.civil_kind() != Some(CivilKind::Alignment) {
            return None;
        }
        self.decode().strings.into_iter().find(|s| s.trim_start().starts_with('{'))
    }

    /// The track gauge of a rail alignment (0 for the other types).
    pub fn alignment_track_gauge(&self) -> Option<f64> {
        let (data, start, end) = self.main_stream()?;
        alignment::track_gauge(data, start, end)
    }

    /// What kind of alignment this is (Alignment Properties' type).
    pub fn alignment_type(&self) -> Option<AlignmentType> {
        self.alignment_type_at().map(|(t, _)| t)
    }

    /// The station anchors of an alignment (see [`AlignmentAnchor`]), in
    /// the order stored (by identifier).
    pub fn alignment_anchors(&self) -> Option<Vec<AlignmentAnchor>> {
        let (data, start, end) = self.main_stream()?;
        alignment::anchors(data, start, end)
    }

    /// Offset, side, locking, regions, widenings and parent anchors of an
    /// offset alignment.
    pub fn alignment_offset_parameters(&self) -> Option<OffsetParameters> {
        let (AlignmentType::Offset, pos) = self.alignment_type_at()? else {
            return None;
        };
        let (data, _, end) = self.main_stream()?;
        alignment::offset_parameters(data, pos, end)
    }

    /// Geometry points (TS, SC, PC, ...) along the first solved run of a
    /// Civil 3D alignment.
    pub fn alignment_geometry_points(&self) -> Vec<GeometryPoint> {
        self.alignment_elements()
            .map(|elements| alignment::geometry_points(&elements))
            .unwrap_or_default()
    }

    /// The station stored for a Civil 3D alignment: its reference point's
    /// station, which is the start station only while the reference point
    /// sits where the alignment starts (see [`Self::alignment_reference`]).
    pub fn alignment_start_station(&self) -> Option<f64> {
        if self.civil_kind() != Some(CivilKind::Alignment) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        Some(alignment::start_station(data, start, end))
    }

    /// Where a Civil 3D alignment's reference point lies (the element id
    /// and the fraction along it) and its station.
    pub fn alignment_reference(&self) -> Option<AlignmentReference> {
        if self.civil_kind() != Some(CivilKind::Alignment) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        alignment::reference(data, start, end)
    }

    /// Name template a Civil 3D sample line group gives its sample lines.
    pub fn sample_line_name_template(&self) -> Option<Vec<LabelPart>> {
        if self.civil_kind() != Some(CivilKind::SampleLineGroup) {
            return None;
        }
        self.decode()
            .strings
            .iter()
            .find(|s| s.contains("<["))
            .map(|s| parse_format(s))
    }

    /// Drawing position a single Civil 3D label is anchored at.
    pub fn label_anchor(&self) -> Option<Vector2> {
        if self.civil_kind() != Some(CivilKind::Label) {
            return None;
        }
        let projection = match self.dxf_name.as_str() {
            "AECC_STATION_ELEVATION_LABEL" => false,
            "AECC_PROFILE_PROJECTION_LABEL" => true,
            _ => return None,
        };
        let (data, start, end) = self.main_stream()?;
        labels::anchor(data, start, end, projection)
    }

    /// Stations a Civil 3D label group places labels at, in order. The
    /// station label groups (`AECC_ALIGNMENT_STATION_LABEL_GROUP` and the
    /// profile's `AECC_VALIGNMENT_STATION_LABEL_GROUP`, with their minor
    /// station groups) and the profile curve/PVI/line groups read here;
    /// a group whose labels name no station (the geometry point groups)
    /// stays empty.
    pub fn label_stations(&self) -> Vec<f64> {
        if self.civil_kind() != Some(CivilKind::Label) {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| {
                // The alignment station groups close their settings with a
                // range and an increment (see `group_stations`); the
                // profile station groups go straight to their class run.
                if matches!(self.dxf_name.as_str(), "AECC_ALIGNMENT_STATION_LABEL_GROUP" | "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP") {
                    labels::group_stations(data, start, end)
                } else {
                    labels::stations(data, start, end)
                }
            })
            .unwrap_or_default()
    }

    /// Geometry point kinds a geometry point label group
    /// (`AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP`) labels: `1` the alignment's
    /// beginning, `2` its end, `3` and up the geometry points between.
    pub fn label_geometry_point_kinds(&self) -> Vec<u8> {
        if self.dxf_name != "AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP" {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| labels::group_point_kinds(data, start, end))
            .unwrap_or_default()
    }

    /// A section view data band's label group
    /// (`AECC_SECTIONDATABAND_LABELGROUP`), by its fields; `None` when the
    /// record stores a form the crate does not read (a label set in the
    /// settings, nested labels, overrides, or key values beyond numbers —
    /// the corpus's 19 records carry none of these).
    pub fn section_data_band_group(&self) -> Option<SectionDataBandGroup> {
        if self.dxf_name != "AECC_SECTIONDATABAND_LABELGROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section_bands::group(data, start, end)
    }

    /// Offsets a section view data band's labels name (see
    /// [`Self::section_data_band_group`]), in record order; empty for a
    /// group this crate does not read.
    pub fn section_data_band_offsets(&self) -> Vec<f64> {
        self.section_data_band_group().map(|g| g.offsets()).unwrap_or_default()
    }

    /// A profile view's vertical geometry band label group
    /// (`AECC_VERTICALGEOMETRYBAND_LABELGROUP`), by its fields; the
    /// class shares the section data band's record family (the band
    /// group grammar the application writes for the profile view's
    /// bands), so the same typed fields read it — labels with their
    /// keys, the settings words and doubles, the stagger, the band
    /// range and the band number (the capture's record reads with band
    /// 2). `None` when the record stores a form the crate does not
    /// read, as [`Self::section_data_band_group`].
    pub fn vertical_geometry_band_group(&self) -> Option<SectionDataBandGroup> {
        if self.dxf_name != "AECC_VERTICALGEOMETRYBAND_LABELGROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section_bands::group(data, start, end)
    }

    /// A section view grade label group
    /// (`AECC_SECTION_GRADEBREAK_LABEL_GROUP`), by its fields; `None`
    /// when the record stores a form the crate does not read (a stored
    /// label of another form than the app-saved stages' — the corpus's
    /// records store no labels, the app-saved P1/P2 stages' records
    /// store five of the app-saved form — settings whose key block is
    /// not the one reference key, or a class tag or header of another
    /// form). The corpus's 265 records (53 in each of its 5
    /// section-view drawings) all read; the app-saved stages' records
    /// read with their stored labels.
    pub fn section_grade_break_group(&self) -> Option<SectionGradeBreakGroup> {
        if self.dxf_name != "AECC_SECTION_GRADEBREAK_LABEL_GROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section_grade_breaks::group(data, start, end)
    }

    /// An offset label group (`AECC_SECTION_OFFSET_LABEL_GROUP`, the
    /// application's `AeccDbSectionOffsetLabeling`), by its fields; see
    /// [`SectionOffsetLabelGroup`]. `None` when the record stores a form
    /// the crate does not read (a label with a nested label, an
    /// override block, a key block beyond the class's own keys or a
    /// position key of another form, a node head or id list of another
    /// form, a header or settings key block of another form). The
    /// capture's record (L3_section_labels_done, one group over one
    /// section and view) reads; the application's own saved P1/P2
    /// stages' records read with their slot labels (see
    /// [`SectionOffsetPosition`]). The section, the label style and the
    /// section view are the record's references, not stored fields.
    pub fn section_offset_label_group(&self) -> Option<SectionOffsetLabelGroup> {
        if self.dxf_name != "AECC_SECTION_OFFSET_LABEL_GROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section_labels::offset_group(data, start, end)
    }

    /// A minor offset label group (`AECC_SECTION_MINOR_OFFSET_LABEL_GROUP`,
    /// the application's `AeccDbSectionMinorOffsetLabeling`), by its
    /// fields; see [`SectionMinorOffsetLabelGroup`]. `None` for a form
    /// the crate does not read (see
    /// [`Self::section_offset_label_group`], whose refusals this class
    /// shares — except the captured drag override, which reads as the
    /// label's `override_position`). The record's handle stream
    /// ends in one more reference than the other classes': the offset
    /// label group of the same view.
    pub fn section_minor_offset_label_group(&self) -> Option<SectionMinorOffsetLabelGroup> {
        if self.dxf_name != "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section_labels::minor_offset_group(data, start, end)
    }

    /// A link label group (`AECC_SECTION_SEGMENT_LABEL_GROUP`, the
    /// application's `AeccDbSectionSegmentLabeling`), by its fields; see
    /// [`SectionSegmentLabelGroup`]. `None` for a form the crate does
    /// not read (see [`Self::section_offset_label_group`]).
    pub fn section_segment_label_group(&self) -> Option<SectionSegmentLabelGroup> {
        if self.dxf_name != "AECC_SECTION_SEGMENT_LABEL_GROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section_labels::segment_group(data, start, end)
    }

    /// A corridor point label group
    /// (`AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP`, the application's
    /// `AeccDbSectionCorridorPointLabeling`), by its fields; see
    /// [`SectionCorridorPointGroup`]. `None` for a form the crate does
    /// not read: a stored label of another form (the record either
    /// stores no labels — the application generates the corridor point
    /// labels from the corridor's feature points — or one label per
    /// labelled point of the corridor section) or a header or settings
    /// key block of another form.
    pub fn section_corridor_point_group(&self) -> Option<SectionCorridorPointGroup> {
        if self.dxf_name != "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section_labels::corridor_point_group(data, start, end)
    }

    /// An offset elevation label (`AECC_OFFSET_ELEVATION_LABEL`), by
    /// its fields; `None` when the record stores a form the crate does
    /// not read (not exactly one label over the class's own keys, a
    /// settings key block that is not the one reference key, or a
    /// class tag or header of another form). The corpus's 12 records
    /// (Plan Production-Section Sheets-Create: two per each of six
    /// section views) all read. The section view the label sits on,
    /// its collector style and the label style are the record's
    /// references, not stored fields.
    pub fn offset_elevation_label(&self) -> Option<OffsetElevationLabel> {
        if self.dxf_name != "AECC_OFFSET_ELEVATION_LABEL" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        offset_labels::label(data, start, end)
    }

    /// A section view depth label (`AECC_SECTION_VIEW_DEPTH_LABEL`),
    /// by its fields; `None` when the record stores a form the crate
    /// does not read (not exactly one label over the class's own keys,
    /// a settings key block that is not the one reference key, or a
    /// class tag or header of another form). The corpus's 3 records
    /// (Sections-Data-Band, all on one section view) all read. The
    /// section view the label sits on and its collector style are the
    /// record's references, not stored fields.
    pub fn section_view_depth_label(&self) -> Option<SectionViewDepthLabel> {
        if self.dxf_name != "AECC_SECTION_VIEW_DEPTH_LABEL" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        depth_labels::label(data, start, end)
    }

    /// A catchment area label (`AECC_CATCHMENTAREA_LABEL`), by its
    /// fields; `None` when the record stores a form the crate does not
    /// read (not exactly one label over the class's keyless node, a
    /// settings key block that is not the one reference key, or a class
    /// tag or header of another form). The capture's one record (the
    /// application-added label of the Grading-3 catchment round) reads:
    /// the label stores no keys — its text is the label style's — and
    /// carries the settings (the label-set key `0x0F00B590`, the words
    /// `69, 1`, the four doubles and the stagger) and the class's own
    /// 135-bit run verbatim. The labelled catchment (soft and hard in
    /// the handle stream) and the collector style (hard) are the
    /// record's references, not stored fields.
    pub fn catchment_area_label(&self) -> Option<CatchmentAreaLabel> {
        if self.dxf_name != "AECC_CATCHMENTAREA_LABEL" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        catchment_labels::label(data, start, end)
    }

    /// A catchment (`AECC_CATCHMENT`, the application's
    /// `AeccDbCatchmentArea`) by the fields the application's saved
    /// records confirm — its name and the two records its reference
    /// slots point at; see [`catchments::Catchment`]. `None` when the
    /// record is of another class or does not read as the captured
    /// form (the class's own text first, the name in the third slot,
    /// five reference slots).
    pub fn catchment(&self) -> Option<Catchment> {
        if self.dxf_name != "AECC_CATCHMENT" {
            return None;
        }
        let decoded = self.decode();
        catchments::catchment(&decoded.strings, &self.typed_handles())
    }

    /// The boundary of a catchment (`AECC_CATCHMENT`), its first point again
    /// at the end.
    pub fn catchment_boundary(&self) -> Option<Vec<crate::types::Vector3>> {
        if self.dxf_name != "AECC_CATCHMENT" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        catchments::boundary(data, start, end)
    }

    /// A pipe network label — a pipe plan label (`AECC_PIPE_LABEL`), a
    /// structure plan label (`AECC_STRUCTURE_LABEL`), a pipe profile
    /// label (`AECC_PIPE_PROFILE_LABEL`), a structure profile label
    /// (`AECC_STRUCTURE_PROFILE_LABEL`) or a spanning pipe label
    /// (`AECC_SPANNING_PIPE_LABEL`) — by its fields; see
    /// [`NetworkPartLabel`]. `None` when the record stores a form the
    /// crate does not read (not exactly one label over the class's own
    /// keys, a settings key block that is not the one reference key, or
    /// a class tag or header of another form). The corpus's 52 records
    /// (Pipe Networks-3B and -3C) all read.
    pub fn network_part_label(&self) -> Option<NetworkPartLabel> {
        let kind = NetworkLabelKind::of_dxf_name(&self.dxf_name)?;
        let (data, start, end) = self.main_stream()?;
        net_labels::group(kind, data, start, end)
    }

    /// A surface slope label (`AECC_SURFACE_SLOPE_LABEL`) by its
    /// fields; see [`SurfaceLabel`]. `None` when the record stores a
    /// form the crate does not read (see the [surface
    /// labels](surface_labels) module docs) or when the record is of
    /// another class.
    pub fn surface_slope_label(&self) -> Option<SurfaceLabel> {
        if self.dxf_name != "AECC_SURFACE_SLOPE_LABEL" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        surface_labels::surface_slope_label(data, start, end)
    }

    /// A surface spot elevation label (`AECC_SURFACE_ELEVATION_LABEL`)
    /// by its fields; see [`SurfaceLabel`]. `None` when the record
    /// stores a form the crate does not read (see the [surface
    /// labels](surface_labels) module docs) or when the record is of
    /// another class.
    pub fn spot_elevation_label(&self) -> Option<SurfaceLabel> {
        if self.dxf_name != "AECC_SURFACE_ELEVATION_LABEL" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        surface_labels::spot_elevation_label(data, start, end)
    }

    /// Offset from the labelled point to where a dragged label sits, `None`
    /// for a label left in place.
    pub fn label_dragged_offset(&self) -> Option<Vector2> {
        if self.civil_kind() != Some(CivilKind::Label) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        labels::dragged_offset(data, start, end)?
    }

    /// Each label's offset from the point it labels to where it was
    /// dragged, in the order the record numbers its labels (a group's
    /// sub-labels); `None` for a label left in place. Empty when the record
    /// does not read.
    pub fn label_dragged_offsets(&self) -> Vec<Option<Vector2>> {
        if self.civil_kind() != Some(CivilKind::Label) {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| labels::dragged_offsets(data, start, end))
            .unwrap_or_default()
    }

    /// The dimension anchor a Civil 3D label record gives its labels by
    /// default (see [`LabelDimensionAnchor`]).
    pub fn label_dimension_anchor(&self) -> Option<LabelDimensionAnchor> {
        if self.civil_kind() != Some(CivilKind::Label) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        labels::dimension_anchor(data, start, end)
    }

    /// A geometry point label group's labels' geometry point references
    /// (see [`GeometryPointRef`]): the alignment element each label
    /// anchors and which of its begin/end the label names; empty on
    /// every other class.
    pub fn label_geometry_point_refs(&self) -> Vec<GeometryPointRef> {
        if self.dxf_name != "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP" {
            return Vec::new();
        }
        let Some((data, start, end)) = self.main_stream() else { return Vec::new() };
        labels::geometry_point_refs(data, start, end).unwrap_or_default()
    }

    /// Ids of the profile entities a profile label group
    /// (`AECC_VALIGNMENT_*_LABEL_GROUP`) labels; see
    /// [`Self::profile_entity_ids`].
    pub fn label_entity_ids(&self) -> Vec<i32> {
        if !self.dxf_name.starts_with("AECC_VALIGNMENT_") {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| labels::labelled_entity_ids(data, start, end))
            .unwrap_or_default()
    }

    /// A label group's whole record, lossless (see [`LabelGroupRecord`]);
    /// `None` for a form the grammar does not map (an unknown class tag
    /// or property type, non-UTF-16 text, a color key with an index word,
    /// a record whose close does not fit).
    pub fn label_group_record(&self) -> Option<LabelGroupRecord> {
        self.label_group_record_at().map(|(r, _, _)| r)
    }

    /// [`Self::label_group_record`] with the class body's bit range in
    /// [`arch::ToolsetEntity::raw_dwg_data`].
    pub fn label_group_record_at(&self) -> Option<(LabelGroupRecord, usize, usize)> {
        if self.civil_kind() != Some(CivilKind::Label) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        // The surface contour class's second header form carries the
        // extra 8-bit field (see `LabelGroupRecord::form_byte`); no
        // other label class's corpus record does.
        let record = if self.dxf_name == "AECC_SURFACE_CONTOUR_LABEL_GROUP" {
            labels::contour_record_full(data, start, end)?
        } else {
            labels::record_full(data, start, end)?
        };
        Some((record, start, end))
    }

    /// The label record of an alignment station equation label group
    /// (`AECC_ALIGNMENT_STAEQU_LABEL_GROUP`,
    /// `AeccDbAlignmentStaEquLabeling`); `None` on every other class.
    /// The corpus's records are empty groups: no labels, and a class run
    /// that ends at its range (see [`Self::label_group_range`]).
    pub fn sta_equation_label_record(&self) -> Option<LabelGroupRecord> {
        if self.dxf_name != "AECC_ALIGNMENT_STAEQU_LABEL_GROUP" {
            return None;
        }
        self.label_group_record()
    }

    /// The label record of an alignment design speed label group
    /// (`AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP`,
    /// `AeccDbAlignmentDesignSpeedLabeling`); `None` on every other
    /// class. The corpus's records are empty groups or carry one
    /// design-speed label; the class run ends at its range.
    pub fn design_speed_label_record(&self) -> Option<LabelGroupRecord> {
        if self.dxf_name != "AECC_ALIGNMENT_DESIGNSPEED_LABEL_GROUP" {
            return None;
        }
        self.label_group_record()
    }

    /// The label record of a superelevation critical point label group
    /// (`AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP`,
    /// `AeccDbAlignmentSuperelevationLabeling`); `None` on every other
    /// class. The corpus's records are empty groups or carry a
    /// critical-point table; the class run continues past its range with
    /// a section this crate does not map (kept raw in
    /// [`LabelGroupRecord::residual`]).
    pub fn superelevation_label_record(&self) -> Option<LabelGroupRecord> {
        if self.dxf_name != "AECC_ALIGNMENT_SUPERELEVATION_LABEL_GROUP" {
            return None;
        }
        self.label_group_record()
    }

    /// The label record of an alignment vertical geometry point label
    /// group (`AECC_ALIGNMENT_VAGEOMPOINT_LABELING`,
    /// `AeccDbAlignmentVAGeomPointLabeling`); `None` on every other
    /// class. The corpus's records are empty groups or carry a geometry
    /// point table; the class run continues past its range with a
    /// section this crate does not map (kept raw in
    /// [`LabelGroupRecord::residual`]).
    pub fn va_geom_point_label_record(&self) -> Option<LabelGroupRecord> {
        if self.dxf_name != "AECC_ALIGNMENT_VAGEOMPOINT_LABELING" {
            return None;
        }
        self.label_group_record()
    }

    /// The label record of a sample line label
    /// (`AECC_SAMPLELINE_LABELING`, `AeccDbSampleLineLabeling`); `None`
    /// on every other class. The corpus's records are empty groups or
    /// carry the line's label set; the class run ends at its range.
    pub fn sample_line_label_record(&self) -> Option<LabelGroupRecord> {
        if self.dxf_name != "AECC_SAMPLELINE_LABELING" {
            return None;
        }
        self.label_group_record()
    }

    /// The typed read of a standalone profile grade-break (PVI) label
    /// group (`AECC_VALIGNMENT_PVI_LABEL_GROUP`,
    /// `AeccDbVAlignmentPVILabeling`); `None` on every other class or a
    /// record the grammar does not map. The decode mirrors the writer's
    /// [`PviLabelGroup`] field for field — the keyed labels with their
    /// overrides, the settings' keys, words, doubles and stagger, and
    /// the class run — so a decoded group rebuilds through
    /// [`add_valignment_pvi_label_group`] into the record it was read
    /// from. Each label's keys ride the record's own order: the
    /// application rewrites each loaded record's label keys into its
    /// internal order on save (keys `0x100FC32` / `0x100FC33` /
    /// `0x1A00FF1A` — their meaning is carried, not named; either order
    /// reopens), and the decode accepts both.
    pub fn pvi_label_group(&self) -> Option<PviLabelGroup> {
        if self.dxf_name != "AECC_VALIGNMENT_PVI_LABEL_GROUP" {
            return None;
        }
        let record = self.label_group_record()?;
        Some(PviLabelGroup {
            labels: record.labels,
            keys: record.settings.keys,
            words: record.settings.words,
            doubles: record.settings.doubles,
            stagger: record.settings.stagger,
            class_run: ClassRun { bytes: record.residual, bits: record.residual_bits },
        })
    }

    /// A label record's class run, as far as the grammar maps it: the
    /// range the run opens with ([`LabelGroupRange`]); `None` when the
    /// record does not decode. The superelevation and vertical geometry
    /// point runs continue past the range with a class-specific section
    /// this crate does not map.
    pub fn label_group_range(&self) -> Option<LabelGroupRange> {
        labels::class_run_range(&self.label_group_record()?)
    }

    /// Every entity id a profile label group's records name, with its bit
    /// offset in the record; a PVI label names the tangents on both sides
    /// of its PVI.
    pub fn label_entity_refs(&self) -> Vec<(usize, i32)> {
        if !self.dxf_name.starts_with("AECC_VALIGNMENT_") {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| labels::entity_refs(data, start, end))
            .unwrap_or_default()
    }

    /// The alignment elements an alignment tangent or curve label
    /// (`AECC_ALIGNMENT_TANGENT_LABEL`, `AECC_ALIGNMENT_CURVE_LABEL`)
    /// names, in record order (see [`AlignmentElementLabel`]); empty on
    /// every other class.
    pub fn label_element_labels(&self) -> Vec<AlignmentElementLabel> {
        if self.dxf_name != "AECC_ALIGNMENT_TANGENT_LABEL" && self.dxf_name != "AECC_ALIGNMENT_CURVE_LABEL" {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| labels::element_labels(data, start, end))
            .unwrap_or_default()
    }

    /// The station offset labels a station offset label
    /// (`AECC_STATION_OFFSET_LABEL`) carries, by its fields; `None` on
    /// every other class or when a label carries neither anchor form
    /// (see [`StationOffsetLabel`]; the mcpthree `alsingle` series, all
    /// 30 stage records decode and re-encode bit for bit).
    pub fn station_offset_labels(&self) -> Option<Vec<StationOffsetLabel>> {
        if self.dxf_name != "AECC_STATION_OFFSET_LABEL" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        labels::station_offset_labels(data, start, end)
    }

    /// The alignment spiral labels an `AECC_ALIGNMENT_SPIRAL_LABEL`
    /// record carries, in record order (see [`AlignmentSpiralLabel`]);
    /// empty on every other class.
    pub fn label_spiral_labels(&self) -> Vec<AlignmentSpiralLabel> {
        if self.dxf_name != "AECC_ALIGNMENT_SPIRAL_LABEL" {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| labels::spiral_labels(data, start, end))
            .unwrap_or_default()
    }

    /// The alignment PI labels an `AECC_ALIGNMENT_PI_LABEL` or
    /// `AECC_ALIGNMENT_INDEXED_PI_LABEL` record carries, in record order
    /// (see [`AlignmentPiLabel`]); empty on every other class.
    pub fn label_pi_labels(&self) -> Vec<AlignmentPiLabel> {
        if self.dxf_name != "AECC_ALIGNMENT_PI_LABEL" && self.dxf_name != "AECC_ALIGNMENT_INDEXED_PI_LABEL" {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| labels::pi_labels(data, start, end))
            .unwrap_or_default()
    }

    /// The section view group plots of a sample line group that lists its
    /// lines (see [`SectionViewGroupPlot`]).
    pub fn section_view_group_plots(&self) -> Option<Vec<SectionViewGroupPlot>> {
        if self.civil_kind() != Some(CivilKind::SampleLineGroup) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        sample_lines::group_plots(data, start, end)
    }

    /// Sample lines a Civil 3D sample line group generates.
    pub fn sample_lines(&self) -> Option<SampleLines> {
        if self.civil_kind() != Some(CivilKind::SampleLineGroup) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        sample_lines::sample_lines(data, start, end)
    }

    /// Station/elevation polylines of a Civil 3D profile.
    pub fn profile_polylines(&self) -> Vec<Vec<Vector2>> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return Vec::new();
        }
        self.main_stream()
            .map(|(data, start, end)| profile::polylines(data, start, end))
            .unwrap_or_default()
    }

    /// The profile in 3D over `alignment` (the alignment it belongs to),
    /// where both exist: a point at every profile vertex, every centerline
    /// vertex and the ends of the overlap, placed on the centerline at its
    /// station with the profile's elevation. Station equations are not
    /// applied.
    pub fn profile_over(&self, alignment: &ToolsetEntity) -> Vec<Vec<crate::types::Vector3>> {
        let Some(first) = alignment.alignment_start_station() else {
            return Vec::new();
        };
        let Some(run) = alignment.alignment_polylines().into_iter().next() else {
            return Vec::new();
        };
        let mut along = vec![first];
        for w in run.windows(2) {
            along.push(along.last().unwrap() + w[0].distance(&w[1]));
        }
        // Linear interpolation of `values` over ascending `keys` at `k`.
        fn lerp<T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + std::ops::Mul<f64, Output = T>>(keys: &[f64], values: &[T], k: f64) -> T {
            let i = keys.partition_point(|s| *s <= k).clamp(1, keys.len() - 1);
            let (k0, k1) = (keys[i - 1], keys[i]);
            let t = if k1 > k0 { ((k - k0) / (k1 - k0)).clamp(0.0, 1.0) } else { 0.0 };
            values[i - 1] + (values[i] - values[i - 1]) * t
        }
        if run.len() < 2 {
            return Vec::new();
        }
        self.profile_polylines()
            .into_iter()
            .filter(|line| line.len() > 1 && line.windows(2).all(|w| w[0].x <= w[1].x))
            .filter_map(|line| {
                let stations: Vec<f64> = line.iter().map(|p| p.x).collect();
                let elevations: Vec<f64> = line.iter().map(|p| p.y).collect();
                let lo = stations[0].max(along[0]);
                let hi = stations[stations.len() - 1].min(*along.last().unwrap());
                if hi <= lo {
                    return None;
                }
                let mut at: Vec<f64> = stations.iter().chain(&along).copied().filter(|s| (lo..=hi).contains(s)).collect();
                at.extend([lo, hi]);
                at.sort_by(f64::total_cmp);
                at.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                Some(
                    at.into_iter()
                        .map(|s| {
                            let xy = lerp(&along, &run, s);
                            crate::types::Vector3::new(xy.x, xy.y, lerp(&stations, &elevations, s))
                        })
                        .collect(),
                )
            })
            .collect()
    }

    /// Tangents and vertical curves of a Civil 3D profile in
    /// station/elevation.
    pub fn profile_pieces(&self) -> Vec<(ProfilePiece, Vec<Vector2>)> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return Vec::new();
        }
        self.main_stream()
            .map(|(data, start, end)| profile::pieces(data, start, end))
            .unwrap_or_default()
    }

    /// PVIs of a Civil 3D design profile.
    pub fn profile_pvis(&self) -> Vec<Pvi> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return Vec::new();
        }
        self.main_stream()
            .map(|(data, start, end)| profile::pvis(data, start, end))
            .unwrap_or_default()
    }

    /// The sampled station/elevation chain of a Civil 3D surface profile
    /// (`ProfileType` surface/EG): the elevations the application recorded
    /// when it sampled the record's source surface. They are recorded, not
    /// computed at view time — of Assembly-2a's "Centerline EG" 325 points
    /// only 44 match a fresh `TinSurface.FindElevationAtXY` bit-exact
    /// (live-verified 2026-11-30) — so a decoded record keeps them only
    /// through this chain. Reads the kind-7 whole sampled record and the
    /// kind-5 offset-sampled record (whose pieces restart at resampled
    /// joints; the landings join the chain). Empty for design profiles
    /// (their entity list reads through [`Self::profile_pvis`] and
    /// [`Self::profile_pieces`]) and for forms the grammar refuses (see
    /// `profile::surface_chain`).
    pub fn profile_surface_chain(&self) -> Vec<Pvi> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| profile::surface_chain(data, start, end))
            .unwrap_or_default()
    }

    /// Ids of a design profile's entities in link order, each marked `true`
    /// for a curve, with a fixed tangent's end station; profile label
    /// groups name the entities they label by these ids.
    pub fn profile_entity_ids(&self) -> Vec<(i32, bool, Option<f64>)> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return Vec::new();
        }
        self.main_stream()
            .map(|(data, start, end)| profile::entity_ids(data, start, end))
            .unwrap_or_default()
    }

    /// A design profile's entities as their records store them, in stored
    /// order (follow `previous`/`next` for link order): ids, links,
    /// constraint and the stored parameters, as
    /// [`Self::alignment_elements`] gives an alignment's. `None` for
    /// another object or when the grammar refuses the entity section; an
    /// empty list for a profile without entities.
    pub fn profile_stored_entities(&self) -> Option<Vec<StoredProfileEntity>> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        profile::stored_entities(data, start, end)
    }

    /// The fields a profile record stores before its entity list: the
    /// kind word, the station range, the offset a sampled chain is sampled
    /// at and an offset profile's offset, as stored. `None` for another
    /// object or when the section does not read.
    pub fn profile_header(&self) -> Option<ProfileHeader> {
        (self.civil_kind() == Some(CivilKind::Profile)).then_some(())?;
        let (data, start, end) = self.main_stream()?;
        profile::header(data, start, end)
    }

    /// The free vertical curve definitions at a layout profile's inner
    /// PVIs, in station order, one entry per inner PVI
    /// ([`VerticalCurve::None`] where it has no curve): the values
    /// [`crate::classes::aec::civil::set_profile_pvis`] takes. `None` when the
    /// entities are not that form: another kind, or a curve the free
    /// forms cannot name (a fixed or floating curve of an
    /// entity-by-entity profile, a floating or free tangent).
    pub fn profile_vertical_curves(&self) -> Option<Vec<VerticalCurve>> {
        use crate::classes::aec::civil::StoredProfileDefinition as D;
        let stored = self.profile_stored_entities()?;
        // The entities are linked along the profile, whatever their ids and
        // their order in the record: a tangent, the curve at the PVI after
        // it if that has one, the next tangent.
        let mut out: Vec<VerticalCurve> = Vec::new();
        let mut next = stored.iter().find(|e| e.previous == 0);
        let mut walked = 0;
        let mut after_tangent = false;
        while let Some(entity) = next {
            walked += 1;
            (walked <= stored.len()).then_some(())?;
            next = match entity.next {
                0 => None,
                id => Some(stored.iter().find(|e| e.id == id)?),
            };
            if matches!(entity.definition, D::Tangent { .. }) {
                if after_tangent {
                    out.push(VerticalCurve::None);
                }
                after_tangent = true;
                continue;
            }
            // A curve joins two tangents.
            (after_tangent && next.is_some()).then_some(())?;
            after_tangent = false;
            let curve = match entity.definition {
                D::ParabolaLength(v) => VerticalCurve::Parabola(v),
                D::ParabolaK(v) => VerticalCurve::ParabolaK(v),
                D::ParabolaRadius(v) => VerticalCurve::ParabolaRadius(v),
                D::ParabolaThrough(p) => VerticalCurve::ParabolaThrough(p),
                D::CircularLength(v) => VerticalCurve::CircularLength(v),
                D::CircularRadius(v) => VerticalCurve::Circular(v),
                D::CircularThrough(p) => VerticalCurve::CircularThrough(p),
                D::Asymmetric { before, after } => VerticalCurve::Asymmetric { before, after },
                _ => return None,
            };
            out.push(curve);
        }
        (walked == stored.len()).then_some(out)
    }

    /// The alignment a profile belongs to.
    pub fn profile_alignment(&self) -> Option<u64> {
        (self.civil_kind() == Some(CivilKind::Profile)).then_some(())?;
        self.typed_handles().get(12).map(|r| r.0).filter(|h| *h != 0)
    }

    /// The surface a surface profile samples.
    pub fn profile_surface(&self) -> Option<u64> {
        (self.civil_kind() == Some(CivilKind::Profile)).then_some(())?;
        self.typed_handles().get(13).map(|r| r.0).filter(|h| *h != 0)
    }

    /// Design Criteria settings of a design profile.
    pub fn profile_criteria(&self) -> Option<ProfileCriteria> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        profile::criteria(data, start, end)
    }

    /// Minimum K values design criteria give each parabolic vertical curve
    /// of a design profile.
    pub fn profile_curve_minimum_k(&self) -> Vec<CurveMinimumK> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return Vec::new();
        }
        self.main_stream()
            .map(|(data, start, end)| profile::curve_minimum_k(data, start, end))
            .unwrap_or_default()
    }

    /// An offset profile's source, slope, offset and entity map (`None` for
    /// other profiles).
    pub fn profile_offset(&self) -> Option<OffsetProfile> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let mut o = profile::offset_profile(data, start, end)?;
        o.source = self.typed_handles().get(15)?.0;
        Some(o)
    }

    /// The alignment's name: its fourth string, or for a data shortcut (the
    /// fourth string the source drawing) the name after `.dwg:` in the
    /// reference.
    pub fn alignment_name(&self) -> Option<String> {
        if self.civil_kind() != Some(CivilKind::Alignment) {
            return None;
        }
        let strings = self.decode().strings;
        if let Some(reference) = strings.iter().find_map(|s| s.rsplit_once(".dwg:")) {
            return Some(reference.1.to_string());
        }
        // The application stores a created-by name before the alignment's
        // own (2027 samples: "AeccImpAlignment", "", "", "Administrator",
        // "Centerline (1)"); records this crate writes keep the name at
        // index 3. Prefer the first non-empty string from index 4, then 3.
        strings
            .get(4)
            .filter(|s| !s.is_empty())
            .cloned()
            .or_else(|| strings.get(3).filter(|s| !s.is_empty()).cloned())
    }

    /// The profile's name: the string after the record's three header texts
    /// and those of its class keys (its label point names among them, in the
    /// language of the program that made it).
    pub fn profile_name(&self) -> Option<String> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let texts = profile::keys_with_values(data, start, end)?.iter().filter(|(key, _)| key >> 24 == 0x04).count();
        self.decode().strings.get(3 + texts).cloned()
    }

    /// The design criteria file and its Minimum K Table, when a profile uses
    /// one.
    pub fn profile_criteria_file(&self) -> Option<[String; 2]> {
        if self.civil_kind() != Some(CivilKind::Profile) {
            return None;
        }
        let strings = self.decode().strings;
        let at = strings.iter().position(|s| s.contains("<DATADIR>"))?;
        Some([strings.get(at.checked_sub(1)?)?.clone(), strings.get(at + 1)?.clone()])
    }

    /// Placement and ranges of a Civil 3D profile view.
    pub fn profile_view_frame(&self) -> Option<ProfileViewFrame> {
        if self.civil_kind() != Some(CivilKind::ProfileView) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        profile::view_frame_stored(data, start, end)
    }
    /// The bands of a Civil 3D profile view's bands table, in the record's
    /// stored row order, each with its style and profile references (see
    /// [`profile::ProfileViewBandRow`]). `None` outside the record
    /// grammar or where the view's references are not the layout this
    /// crate writes.
    pub fn profile_view_bands(&self) -> Option<Vec<ProfileViewBandRow>> {
        if self.civil_kind() != Some(CivilKind::ProfileView) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        profile::view_band_rows(data, start, end, &self.typed_handles())
    }

    /// Baseline and feature lines of a Civil 3D corridor as (station, world
    /// point) runs.
    pub fn corridor_feature_lines(&self) -> Vec<Vec<(f64, crate::types::Vector3)>> {
        if self.civil_kind() != Some(CivilKind::Corridor) {
            return Vec::new();
        }
        self.main_stream()
            .map(|(data, start, end)| corridor::feature_lines(data, start, end))
            .unwrap_or_default()
    }

    /// Input parameters of a subassembly with their current
    /// values, in the order the record stores them (integers, doubles,
    /// strings).
    pub fn subassembly_parameters(&self) -> Option<Vec<Parameter>> {
        if self.civil_kind() != Some(CivilKind::Subassembly) {
            return None;
        }
        let strings = self.decode().strings;
        let (data, start, end) = self.main_stream()?;
        subassembly::parameters(data, start, end, &strings)
    }

    /// Cross-section shape a Civil 3D subassembly last generated, in its
    /// own (offset, elevation) frame.
    pub fn subassembly_shape(&self) -> Option<SubassemblyShape> {
        if self.civil_kind() != Some(CivilKind::Subassembly) {
            return None;
        }
        let strings = self.decode().strings;
        let (data, start, end) = self.main_stream()?;
        subassembly::find(data, start, end, &strings)
    }

    /// Handle of the assembly a Civil 3D subassembly belongs to.
    pub fn subassembly_assembly(&self) -> Option<u64> {
        if self.civil_kind() != Some(CivilKind::Subassembly) {
            return None;
        }
        // Body handles: two nulls (one in Civil 3D 2013), then the owning
        // assembly.
        self.decode().handles.iter().take(3).skip(1).copied().find(|h| *h != 0)
    }

    /// Site container (`AECC_FEATURE_STYLE`) of a Civil 3D feature line
    /// (`AECC_FEATURE_LINE`). The record keeps no geometry: its points are
    /// an edge of the container's [`Topology`], see
    /// [`ToolsetObject::site_members`].
    pub fn feature_line_container(&self) -> Option<u64> {
        if self.dxf_name != "AECC_FEATURE_LINE" {
            return None;
        }
        // Body handles: a null, then the site container twice.
        self.decode().handles.iter().copied().find(|h| *h != 0)
    }

    /// The feature line's edge in its site container's [`Topology`] (see
    /// [`Self::feature_line_container`]):
    ///
    /// ```text
    /// BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04, 6 bits (010010,
    ///   a keyed class head without keys), 128 zero bits, BL marker, BL edge,
    ///   7 bits, BS 0x04BE
    /// ```
    /// The keyed form uses the same header as [`Self::auto_feature_line_edge`].
    /// Both forms accept marker 0 or 1 before the edge.
    pub fn feature_line_edge(&self) -> Option<i32> {
        if self.dxf_name != "AECC_FEATURE_LINE" {
            return None;
        }
        let (marker, edge) = self.site_feature_line_edge()?;
        matches!(marker, 0 | 1).then_some(edge)
    }

    /// Name and description of a feature line. Records the application
    /// itself left unnamed read `("", "")` — the name slot is genuinely
    /// empty there, not a missed read: the corpus's 30
    /// `AECC_FEATURE_LINE` records (Grading-3/3A/4/5/6/7/8,
    /// Assembly-3a) all keep one text form
    ///
    /// ```text
    /// "AeccImpFeatureLine", description, second reserved text, name
    /// ```
    ///
    /// with both middle texts empty on every record and the name empty
    /// on 25 of them (Grading-3A's 12, Grading-3's "ABC 1"/"ABC
    /// 2"/"CDEF 1", Assembly-3a's "Existing Road EOP" and Grading-6's
    /// line are the named five); the text stream holds exactly these
    /// four strings, so nothing is left unread. Which of the two middle
    /// slots carries the description and which a created-by name the
    /// corpus cannot tell — both empty throughout (the record precedents
    /// that do carry a created-by name — the surface's, the alignment's —
    /// store it before the name too, never after).
    pub fn feature_line_name(&self) -> Option<(String, String)> {
        if self.dxf_name != "AECC_FEATURE_LINE" {
            return None;
        }
        // The record opens with its schema's class name (as
        // [`Self::face_name`] gates on "AeccImpFace"); past it the
        // description, the second reserved text, and the name sit in
        // fixed slots. A record without the class-name head, or with an
        // empty name slot, reads as unnamed — never a scan past the
        // slots.
        let strings = self.decode().strings;
        (strings.first().map(String::as_str) == Some("AeccImpFeatureLine"))
            .then(|| {
                (
                    strings.get(3).cloned().unwrap_or_default(),
                    strings.get(1).cloned().unwrap_or_default(),
                )
            })
    }

    /// Site container (`AECC_FEATURE_STYLE`) of a corridor-generated
    /// feature line (`AECC_AUTO_FEATURE_LINE`). The class shares the
    /// regular feature line's envelope: body handles null, then the site
    /// container twice (an `AECC_FEATURELINE_STYLE` handle may follow).
    ///
    /// Census (the 161 Civil Tutorials Drawings, 2026-11-28): the class
    /// occurs only in Corridor-2a/2b, one record each, byte-identical —
    /// its container is the "Corridor Targets" site's (handle 0x1306,
    /// owner the parcel 0x1305).
    pub fn auto_feature_line_container(&self) -> Option<u64> {
        if self.dxf_name != "AECC_AUTO_FEATURE_LINE" {
            return None;
        }
        self.decode().handles.iter().copied().find(|h| *h != 0)
    }

    /// The auto feature line's edge in its site container's
    /// [`Topology`] (see [`Self::auto_feature_line_container`]). The
    /// record keeps no geometry; like the regular feature line it names
    /// the container edge that carries its points.
    ///
    /// The class body opens with the shared civil header, then the feature
    /// line family schema `BL 0x10025F04` and a 6-bit form word:
    ///
    /// * form `0b01_0101` (keyed, the corridor records' form): 8-bit key
    ///   count, that many keys ([`alignment::key`]), a closing `BL`, then
    ///   121 raw bits — the prefix the parcels use;
    /// * form `0b01_0010` (Civil 3D 2013): 128 raw bits.
    ///
    /// Both then read `BL 0, BL edge`. After the edge the corridor record
    /// carries a 103-bit unnamed tail (compare the site containers' unnamed
    /// record tail); this reads only the head, so the tail needs no mapping.
    /// `None` on any other form word, a non-zero first long, or a refused
    /// key — the keyed prefix's grammar is the parcels'.
    pub fn auto_feature_line_edge(&self) -> Option<i32> {
        if self.dxf_name != "AECC_AUTO_FEATURE_LINE" {
            return None;
        }
        let (marker, edge) = self.site_feature_line_edge()?;
        (marker == 0).then_some(edge)
    }

    /// Feature-line site-edge header shared by the regular and auto classes.
    fn site_feature_line_edge(&self) -> Option<(i32, i32)> {
        let (data, start, end) = self.main_stream()?;
        let mut b = Bits::new(data, start, end);
        for _ in 0..6 {
            b.bit_long()?;
        }
        match b.bits_value(6)? {
            alignment::KEYED => {
                for _ in 0..b.bits_value(8)? {
                    alignment::key(&mut b)?;
                }
                b.bit_long()?;
                b.skip(121)?;
            }
            0b01_0010 => b.skip(128)?,
            _ => return None,
        }
        Some((b.bit_long()?, b.bit_long()?))
    }

    /// Name and creator of a corridor-generated feature line
    /// (`AECC_AUTO_FEATURE_LINE`). The class writes the name at string 4
    /// and the creating user at string 3, after the class tag string
    /// (`AeccImpAutoFeatureLine`) and two empties — one position later than
    /// the regular feature line, which has no creator.
    pub fn auto_feature_line_name(&self) -> Option<(String, String)> {
        if self.dxf_name != "AECC_AUTO_FEATURE_LINE" {
            return None;
        }
        let strings = self.decode().strings;
        (strings.first().map(String::as_str) == Some("AeccImpAutoFeatureLine"))
            .then(|| (strings.get(4).cloned().unwrap_or_default(), strings.get(3).cloned().unwrap_or_default()))
    }

    /// Site container (`AECC_FEATURE_STYLE`) of a corridor feature line
    /// (`AECC_AUTO_CORRIDOR_FEATURE_LINE`) — the class the application's
    /// corridor feature line extraction creates, and the labeled target
    /// of the corridor feature line labels (the 2026-12-13 capture: two
    /// records, each the sole member of its own new container). The
    /// record's body handles open like the other feature line classes'
    /// (two nulls, then the container twice); a null there is `None`,
    /// never a scan.
    pub fn auto_corridor_feature_line_container(&self) -> Option<u64> {
        if self.dxf_name != "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
            return None;
        }
        self.decode().handles.iter().copied().find(|h| *h != 0)
    }

    /// The corridor feature line's edge in its site container's
    /// [`Topology`] (see [`Self::auto_corridor_feature_line_container`]
    /// and [`Self::auto_feature_line_edge`]): the keyed feature-line
    /// head form, then `BL 0, BL edge` (marker 0 in the capture's two
    /// records; edge 1 in each). `None` on any other form word or
    /// marker — the class's other forms are not mapped.
    pub fn auto_corridor_feature_line_edge(&self) -> Option<i32> {
        if self.dxf_name != "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
            return None;
        }
        let (marker, edge) = self.site_feature_line_edge()?;
        (marker == 0).then_some(edge)
    }

    /// Name and link code of a corridor feature line
    /// (`AECC_AUTO_CORRIDOR_FEATURE_LINE`). The class tag string
    /// (`AeccImpAutoCorridorFeatureLine`) opens the text stream; the
    /// name follows at string 4's position (the capture's "Left", the
    /// baseline side the extraction named) and the corridor point code
    /// the label shows at string 6 (the capture's "Daylight" and
    /// "Daylight_Cut"). A record without the class tag head reads as
    /// `None`, never a scan past the slots.
    pub fn auto_corridor_feature_line_name_code(&self) -> Option<(String, String)> {
        if self.dxf_name != "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
            return None;
        }
        let strings = self.decode().strings;
        (strings.first().map(String::as_str) == Some("AeccImpAutoCorridorFeatureLine"))
            .then(|| (strings.get(3).cloned().unwrap_or_default(), strings.get(5).cloned().unwrap_or_default()))
    }

    /// The corridor a corridor feature line (`AECC_AUTO_CORRIDOR_FEATURE_LINE`)
    /// was extracted from — the record's body handles store it in slot 7
    /// (after the container pair, a null and the feature line style); a
    /// null slot reads as `None`.
    pub fn auto_corridor_feature_line_corridor(&self) -> Option<u64> {
        if self.dxf_name != "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
            return None;
        }
        self.decode().handles.get(6).copied().filter(|h| *h != 0)
    }

    /// The feature line style (`AECC_FEATURELINE_STYLE`) a corridor
    /// feature line (`AECC_AUTO_CORRIDOR_FEATURE_LINE`) was extracted
    /// with — the record's body handles store it in slot 6; a null slot
    /// reads as `None`.
    pub fn auto_corridor_feature_line_style(&self) -> Option<u64> {
        if self.dxf_name != "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
            return None;
        }
        self.decode().handles.get(5).copied().filter(|h| *h != 0)
    }

    /// Name and description of a site or parcel (`AECC_PARCEL`). A parcel
    /// keeps `AeccImpFace, "", name, description` when it has its own name
    /// and `AeccImpFace, "", description` when its style's template names
    /// it (measured), its address after them when it has one.
    pub fn face_name(&self) -> Option<(String, String)> {
        if self.dxf_name != "AECC_PARCEL" {
            return None;
        }
        let mut strings = self.decode().strings;
        if strings.first().map(String::as_str) != Some("AeccImpFace") {
            return None;
        }
        if self.parcel_site().is_some() {
            if self.parcel_has_address() {
                strings.pop();
            }
            if strings.len() < 4 {
                return Some((String::new(), strings.get(2).cloned().unwrap_or_default()));
            }
        }
        Some((strings.get(2).cloned().unwrap_or_default(), strings.get(3).cloned().unwrap_or_default()))
    }

    /// Whether a parcel's keys hold its address (its last text then).
    pub fn parcel_has_address(&self) -> bool {
        let Some((data, start, end)) = self.main_stream() else { return false };
        let mut b = Bits::new(data, start, end);
        let mut keys = || -> Option<bool> {
            for _ in 0..6 {
                b.bit_long()?;
            }
            b.bit()?;
            b.bit_long()?;
            b.bits_value(3)?;
            let n = b.bits_value(8)?;
            let mut found = false;
            for _ in 0..n {
                found |= alignment::read_key(&mut b)?.0 == 0x0400_8004;
            }
            Some(found)
        };
        keys().unwrap_or(false)
    }

    /// A parcel's number and the face of its site's topology it covers
    /// (see [`Topology::face_polylines`]); `None` for a site.
    ///
    /// ```text
    /// class head with keys 0x0D00800A BL 0, 0x02008022 BD 0.1,
    ///   0x0200800B BD 1/24, BL 0, 121 zero bits
    /// BL number, BL 0, BL 0, BD 0, 3BD label location, BL 80, BL 1,
    /// 3BD label location, BL 2, BL n, n x BL face, BL 0, B 0, BS 0x04BE
    /// ```
    ///
    /// A parcel a feature line split lies over several faces (PD01); this
    /// gives the first, [`Self::parcel_faces`] all.
    pub fn parcel_face(&self) -> Option<(i32, i32)> {
        let (number, faces) = self.parcel_faces()?;
        Some((number, *faces.first()?))
    }

    /// A parcel's number and every face of its site's topology it covers
    /// (see [`Self::parcel_face`]).
    pub fn parcel_faces(&self) -> Option<(i32, Vec<i32>)> {
        self.parcel_site()?;
        let mut b = self.parcel_fields()?;
        let number = b.bit_long()?;
        for _ in 0..6 {
            b.bit_double()?;
        }
        (parcel_word(b.bit_long()?) && b.bit_long()? == 1).then_some(())?;
        for _ in 0..3 {
            b.bit_double()?;
        }
        (b.bit_long()? == 2).then_some(())?;
        let n = b.bit_long()?;
        (1..=64).contains(&n).then_some(())?;
        Some((number, (0..n).map(|_| b.bit_long()).collect::<Option<_>>()?))
    }

    /// A parcel's number and its parts: one for a parcel of its own, one
    /// more for each parcel a parcel union joined to it, in the order they
    /// were joined. Each part keeps the label location the joined parcel
    /// had and the faces it covers:
    ///
    /// ```text
    /// ... BL 80 or 112, BL k, k x {3BD label location, BL 2, BL n,
    ///   n x BL face}, BL 0, B 0, BS 0x04BE
    /// ```
    ///
    /// (D1, U1: a union of two parcels lists the destination's own part,
    /// then the joined one's.)
    pub fn parcel_entries(&self) -> Option<(i32, Vec<ParcelEntry>)> {
        self.parcel_site()?;
        let mut b = self.parcel_fields()?;
        let number = b.bit_long()?;
        for _ in 0..6 {
            b.bit_double()?;
        }
        parcel_word(b.bit_long()?).then_some(())?;
        let k = b.bit_long()?;
        (1..=1024).contains(&k).then_some(())?;
        let mut entries = Vec::new();
        for _ in 0..k {
            let label = Vector2::new(b.bit_double()?, b.bit_double()?);
            b.bit_double()?;
            (b.bit_long()? == 2).then_some(())?;
            let n = b.bit_long()?;
            (1..=64).contains(&n).then_some(())?;
            entries.push(ParcelEntry { label, faces: (0..n).map(|_| b.bit_long()).collect::<Option<_>>()? });
        }
        Some((number, entries))
    }

    /// Where a parcel's own fields start: past the class header and its
    /// schema-word prefix. The header closes `BL 0x10025F04, 6 bits`; the
    /// word gates the prefix, the parcel fields proper are
    ///
    /// ```text
    /// BL number, BL 0, BL 0, BD 0, 3BD label location, BL 80 or 112,
    /// BL 1, 3BD label location (a copy), BL 2, BL n, n x BL face,
    /// BL 0, B 0, BS 0x04BE
    /// ```
    ///
    /// Prefixes on file (all 54 parcels of Labels-Parcels.dwg, plus the
    /// parcel drawings Parcel-1E/3A):
    ///
    /// * `0b01_0101` (the word this crate writes): 8-bit key count, keys
    ///   (see [`alignment::key`]), then a closing `BL` — 0 in fresh
    ///   records, 16 or 88 in re-saved ones — then 121 bits.
    /// * `0b01_0010` (Civil 3D 2013 parcels, no keys): 128 bits.
    /// * older words (`0..=7`): a raw 32-bit head word whose top byte
    ///   gates the prefix — `0x02`: four raw longs (the 2013 prefix behind
    ///   a head); `0x05`: 8-bit key count, keys, a closing `BL`, then the
    ///   same 121 bits the keyed word carries. A record of an older word
    ///   is admitted only with its whole body validated (label echo,
    ///   faces, tail, exact end); anything else reads `None`.
    fn parcel_fields(&self) -> Option<Bits<'_>> {
        let (data, start, end) = self.main_stream()?;
        let at = parcel_fields_offset(data, start, end)?;
        let mut b = Bits::new(data, start, end);
        b.pos = at;
        Some(b)
    }

    /// Where a parcel's area label sits (the label location after its
    /// number; see [`Self::parcel_face`]).
    pub fn parcel_label(&self) -> Option<Vector2> {
        self.parcel_site()?;
        let mut b = self.parcel_fields()?;
        b.bit_long()?;
        for _ in 0..3 {
            b.bit_double()?;
        }
        Some(Vector2::new(b.bit_double()?, b.bit_double()?))
    }

    /// The site a parcel belongs to (its second reference); `None` for a
    /// site itself.
    pub fn parcel_site(&self) -> Option<u64> {
        if self.dxf_name != "AECC_PARCEL" {
            return None;
        }
        let handles = self.decode().handles;
        (handles.first() == Some(&0)).then(|| handles.get(1).copied()).flatten().filter(|h| *h != 0)
    }

    /// The `AECC_PARCEL_STYLE` a parcel references (its fourth body
    /// handle); `None` for a site, which stores no style.
    pub fn parcel_style(&self) -> Option<u64> {
        if self.dxf_name != "AECC_PARCEL" || self.parcel_site().is_none() {
            return None;
        }
        self.decode().handles.get(3).copied().filter(|h| *h != 0)
    }

    /// The `AECC_FEATURE_STYLE` record an alignment's geometry points are
    /// kept in: its site's container (owned by the site) or, for a siteless
    /// alignment, its companion (owned by the alignment registry). The
    /// alignment references it twice.
    pub fn alignment_container(&self) -> Option<u64> {
        if self.civil_kind() != Some(CivilKind::Alignment) {
            return None;
        }
        let handles = self.decode().handles;
        let (a, b) = (*handles.get(1)?, *handles.get(2)?);
        (a != 0 && a == b).then_some(a)
    }

    /// Number of the point a COGO point entity (`AECC_COGO_POINT`) shows;
    /// the drawing's point database ([`ToolsetObject::cogo_points`]) holds it.
    pub fn cogo_point_number(&self) -> Option<u32> {
        if self.dxf_name != "AECC_COGO_POINT" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        cogo::entity_number(data, start, end)
    }

    /// Points of a Civil 3D section (`AECC_SECTION`, `AECC_SECTION_CORRIDOR`)
    /// in its (offset, elevation) frame, with the point pairs it links —
    /// the stored chain in full, the swath-edge pairs the application's
    /// live getter omits included. A corridor section's record stores no
    /// geometry, so both lists come back empty for one.
    pub fn section_geometry(&self) -> Option<SectionGeometry> {
        if !matches!(self.dxf_name.as_str(), "AECC_SECTION" | "AECC_SECTION_CORRIDOR") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section::geometry(data, start, end)
    }

    /// Frame of a Civil 3D section view (`AECC_GRAPH_SECTION_VIEW`): where it
    /// draws offsets and elevations.
    pub fn section_view_frame(&self) -> Option<SectionViewFrame> {
        if self.dxf_name != "AECC_GRAPH_SECTION_VIEW" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section::view_frame(data, start, end)
    }

    /// Balance curve of a Civil 3D mass haul line (`AECC_MASSHAULLINE`):
    /// (station, cumulative volume) pairs; place them with the frame of the
    /// mass haul view that shows the line.
    pub fn mass_haul_points(&self) -> Vec<Vector2> {
        if self.dxf_name != "AECC_MASSHAULLINE" {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| section::mass_haul_points(data, start, end))
            .unwrap_or_default()
    }

    /// Frame of a Civil 3D mass haul view (`AECC_MASS_HAUL_VIEW`): where it
    /// draws stations and volumes.
    pub fn mass_haul_view_frame(&self) -> Option<MassHaulViewFrame> {
        if self.dxf_name != "AECC_MASS_HAUL_VIEW" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        section::mass_haul_view_frame(data, start, end)
    }


    /// Station and vertex sides of a sample line
    /// (`AECC_SAMPLE_LINE`): where it crosses its alignment and, per side
    /// (left first), its vertices as `(offset, station less the line's)`
    /// from the alignment outwards. The line's swath widths are its
    /// extreme offsets.
    pub fn sample_line_vertices(&self) -> Option<SampleLineVertices> {
        if self.dxf_name != "AECC_SAMPLE_LINE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let (station, sides) = sample_lines::line_station_and_sides(data, start, end)?;
        Some(SampleLineVertices { station, left: sides[0].clone(), right: sides[1].clone() })
    }

    /// Insertion point of a Civil 3D pressure fitting or appurtenance
    /// (`AECC_FITTING`, `AECC_APPURTENANCE`), stored like a structure's.
    pub fn pressure_part_position(&self) -> Option<crate::types::Vector3> {
        if !matches!(self.dxf_name.as_str(), "AECC_FITTING" | "AECC_APPURTENANCE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        network::structure_at(data, start, end)
    }

    /// Rotation (radians, about Z) of a Civil 3D structure, pressure fitting
    /// or appurtenance (`AECC_STRUCTURE`, `AECC_FITTING`,
    /// `AECC_APPURTENANCE`).
    pub fn network_part_rotation(&self) -> Option<f64> {
        if !matches!(self.dxf_name.as_str(), "AECC_STRUCTURE" | "AECC_FITTING" | "AECC_APPURTENANCE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        network::part_rotation(data, start, end)
    }

    /// Ports of a pressure pipe, fitting or appurtenance
    /// (`AECC_PRESSUREPIPE`, `AECC_FITTING`, `AECC_APPURTENANCE`), in record
    /// order (a pipe's start, then its end). Port `k` connects to the part
    /// of reference `8 + k`.
    pub fn pressure_ports(&self) -> Option<Vec<PressurePort>> {
        let pipe = match self.dxf_name.as_str() {
            "AECC_PRESSUREPIPE" => true,
            "AECC_FITTING" | "AECC_APPURTENANCE" => false,
            _ => return None,
        };
        let (data, start, end) = self.main_stream()?;
        network::pressure_ports(data, start, end, pipe)
    }

    /// Ends, bulge and joint sizes of a Civil 3D pressure pipe
    /// (`AECC_PRESSUREPIPE`).
    pub fn pressure_pipe(&self) -> Option<PressurePipe> {
        if self.dxf_name != "AECC_PRESSUREPIPE" {
            return None;
        }
        let handles = self.decode().handles;
        let (data, start, end) = self.main_stream()?;
        network::pressure_pipe(data, start, end, &handles)
    }

    /// Road stations and region angles of a Civil 3D intersection
    /// (`AECC_INTERSECTION`).
    pub fn intersection_layout(&self) -> Option<IntersectionLayout> {
        if self.dxf_name != "AECC_INTERSECTION" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        intersection::layout(data, start, end)
    }

    /// Start and end of a Civil 3D pipe (`AECC_PIPE`), as stored.
    pub fn pipe_ends(&self) -> Option<(crate::types::Vector3, crate::types::Vector3)> {
        if self.dxf_name != "AECC_PIPE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        network::pipe_ends(data, start, end)
    }

    /// The part definition (`AECC_NETWORK_PART_DEF`) a Civil 3D pipe or
    /// structure applies. Sizes the record does not keep itself live
    /// there: a pipe's `PipeInnerDiameter` (inches), a structure's
    /// `StructInnerDiameter`. A pipe's inverts are its ends lowered by
    /// half of its inner diameter in drawing units (inch / 12 per foot).
    pub fn pipe_part_definition(&self) -> Option<u64> {
        if !matches!(self.dxf_name.as_str(), "AECC_PIPE" | "AECC_STRUCTURE") {
            return None;
        }
        network::part_definition(&self.typed_handles())
    }

    /// A survey figure (`AECC_SVFIGURE`): its name and the name of the
    /// survey site it belongs to.
    pub fn survey_figure(&self) -> Option<SurveyFigure> {
        if self.dxf_name != "AECC_SVFIGURE" {
            return None;
        }
        survey::figure(&self.decode().strings)
    }

    /// Geometry of a survey figure (`AECC_SVFIGURE`): the traverse vertices
    /// the record caches (within the shared solved-point tolerance of the
    /// live application's; see [`survey::SurveyFigureGeometry`]) and the
    /// elevation range its bbox solid stores (the live application's
    /// `MinElevation`/`MaxElevation`, bit for bit).
    pub fn survey_figure_geometry(&self) -> Option<SurveyFigureGeometry> {
        if self.dxf_name != "AECC_SVFIGURE" {
            return None;
        }
        let graphic = super::decode::entity_graphic_data(self)?;
        let (data, start, end) = self.main_stream()?;
        survey::geometry(&data, start, end, &graphic)
    }

    /// Name of a survey network (`AECC_SVNETWORK`).
    pub fn survey_network_name(&self) -> Option<String> {
        if self.dxf_name != "AECC_SVNETWORK" {
            return None;
        }
        survey::network_name(&self.decode().strings)
    }

    /// A sheet (`AECC_SHEET`) a plan production run creates: its label and
    /// its frame's view frame group.
    pub fn sheet(&self) -> Option<view_frames::Sheet> {
        if self.dxf_name != "AECC_SHEET" {
            return None;
        }
        let strings = self.decode().strings;
        view_frames::sheet(&strings, &self.typed_handles())
    }

    /// A superelevation diagram view (`AECC_SUPERELEVATION_DIAGRAM_VIEW`)
    /// of an alignment: its name and the alignment it shows.
    pub fn superelevation_view(&self) -> Option<SuperelevationView> {
        if self.dxf_name != "AECC_SUPERELEVATION_DIAGRAM_VIEW" {
            return None;
        }
        let strings = self.decode().strings;
        alignment::superelevation_view(&strings, &self.typed_handles())
    }

    /// Station of a Civil 3D sample line (`AECC_SAMPLE_LINE`).
    pub fn sample_line_station(&self) -> Option<f64> {
        if self.dxf_name != "AECC_SAMPLE_LINE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        sample_lines::sample_line_station(data, start, end)
    }

    /// A view frame (`AECC_VIEWFRAME`) of a plan production run: its name,
    /// its view frame group and the match lines on its sides.
    pub fn view_frame(&self) -> Option<ViewFrame> {
        if self.dxf_name != "AECC_VIEWFRAME" {
            return None;
        }
        let strings = self.decode().strings;
        view_frames::view_frame(&strings, &self.typed_handles())
    }

    /// The frame rectangle a view frame (`AECC_VIEWFRAME`) record keeps in
    /// its graphic-image section: the four corners of the frame rotated to
    /// the alignment; see [`view_frames::ViewFrameGeometry`].
    pub fn view_frame_geometry(&self) -> Option<ViewFrameGeometry> {
        if self.dxf_name != "AECC_VIEWFRAME" {
            return None;
        }
        let graphic = super::decode::entity_graphic_data(self)?;
        let (data, start, end) = self.main_stream()?;
        view_frames::view_frame_geometry(data, start, end, &graphic)
    }

    /// The rectangles a sheet (`AECC_SHEET`) record keeps in its
    /// graphic-image section; see [`view_frames::SheetGeometry`].
    pub fn sheet_geometry(&self) -> Option<SheetGeometry> {
        if self.dxf_name != "AECC_SHEET" {
            return None;
        }
        let graphic = super::decode::entity_graphic_data(self)?;
        let (data, start, end) = self.main_stream()?;
        view_frames::sheet_geometry(data, start, end, &graphic)
    }

    /// The frame rectangle a section sheet (`AECC_SHEET` of a section-view
    /// production run) record keeps in its graphic-image section — the
    /// cell a section view belongs to by its origin; see
    /// [`view_frames::SectionSheetFrame`]. Reads both known sheet forms:
    /// the one-chain closed walk of a section-view run's sheets, and the
    /// two-chain plan-production form [`Self::sheet_geometry`] reads.
    pub fn section_sheet_frame(&self) -> Option<SectionSheetFrame> {
        if self.dxf_name != "AECC_SHEET" {
            return None;
        }
        let graphic = super::decode::entity_graphic_data(self)?;
        let (data, start, end) = self.main_stream()?;
        view_frames::section_sheet_frame(data, start, end, &graphic)
    }

    /// A match line (`AECC_MATCHLINE`) between two view frames: its name,
    /// its view frame group and the frames on its sides.
    pub fn match_line(&self) -> Option<MatchLine> {
        if self.dxf_name != "AECC_MATCHLINE" {
            return None;
        }
        let strings = self.decode().strings;
        view_frames::match_line(&strings, &self.typed_handles())
    }

    /// The rectangle a match line (`AECC_MATCHLINE`) record keeps in its
    /// graphic-image section: the closed four-corner walk whose bounds are
    /// the live API's `GeometricExtents`; see
    /// [`view_frames::MatchLineGeometry`].
    pub fn match_line_geometry(&self) -> Option<MatchLineGeometry> {
        if self.dxf_name != "AECC_MATCHLINE" {
            return None;
        }
        let graphic = super::decode::entity_graphic_data(self)?;
        let (data, start, end) = self.main_stream()?;
        view_frames::match_line_geometry(data, start, end, &graphic)
    }

    /// A view frame label group (`AECC_VIEWFRAME_LABEL_GROUP`): its whole
    /// record, the view frame group it belongs to, its label style and
    /// the view frames it labels (see
    /// [`ViewFrameLabelGroup`]); `None` for a form the grammar does not
    /// map or a reference layout of another shape.
    pub fn view_frame_label_group(&self) -> Option<ViewFrameLabelGroup> {
        if self.dxf_name != "AECC_VIEWFRAME_LABEL_GROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        plan_prod_labels::view_frame_label_group(data, start, end, &self.typed_handles())
    }

    /// A match line label group (`AECC_MATCHLINE_LABEL_GROUP`): its whole
    /// record, the view frame group it belongs to, its label style and
    /// the match lines it labels (see [`MatchLineLabelGroup`]); `None`
    /// for a form the grammar does not map or a reference layout of
    /// another shape.
    pub fn match_line_label_group(&self) -> Option<MatchLineLabelGroup> {
        if self.dxf_name != "AECC_MATCHLINE_LABEL_GROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        plan_prod_labels::match_line_label_group(data, start, end, &self.typed_handles())
    }

    /// A pipe network band label group (`AECC_PIPENETWORKBAND_LABELGROUP`):
    /// its whole record, the profile view whose band it labels and the
    /// network parts it labels, each label's station range under
    /// [`PipeNetworkBandGroup::station_ranges`]; `None` for a form the
    /// grammar does not map or a reference layout of another shape.
    pub fn pipe_network_band_group(&self) -> Option<PipeNetworkBandGroup> {
        if self.dxf_name != "AECC_PIPENETWORKBAND_LABELGROUP" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        plan_prod_labels::pipe_network_band_group(data, start, end, &self.typed_handles())
    }

    /// Name a Civil 3D pipe network part (`AECC_PIPE`, `AECC_STRUCTURE`)
    /// carries: the text its record's layout pins the name slot to — the
    /// text after the record's `AeccNetworkPartDataField` groups (see
    /// [`network::part_name_slot`]). `None` when the record's layout does
    /// not pin the slot.
    pub fn network_part_name(&self) -> Option<String> {
        let structure = self.dxf_name == "AECC_STRUCTURE";
        if !structure && self.dxf_name != "AECC_PIPE" {
            return None;
        }
        let strings = self.decode().strings;
        let (data, start, end) = self.main_stream()?;
        network::part_name_slot(&data, start, end, &strings, structure)
            .map(|slot| strings[slot].clone())
    }

    /// Number fields of the part data a Civil 3D pipe (`AECC_PIPE`) keeps
    /// itself: flow coefficients, minimum curve radius and the like.
    pub fn pipe_part_fields(&self) -> Vec<PartField> {
        if self.dxf_name != "AECC_PIPE" {
            return Vec::new();
        }
        let strings = self.decode().strings;
        self.main_stream()
            .map(|(data, start, end)| network::pipe_fields(data, start, end, &strings))
            .unwrap_or_default()
    }

    /// Insertion point of a Civil 3D structure (`AECC_STRUCTURE`), read by
    /// the record's fields.
    pub fn structure_position(&self) -> Option<crate::types::Vector3> {
        if self.dxf_name != "AECC_STRUCTURE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        network::structure_at(data, start, end)
    }

    /// Baseline point of a Civil 3D assembly and where each of its
    /// subassemblies attaches.
    pub fn assembly_layout(&self) -> Option<AssemblyLayout> {
        if self.civil_kind() != Some(CivilKind::Assembly) {
            return None;
        }
        let handles = self.decode().handles;
        let (data, start, end) = self.main_stream()?;
        subassembly::assembly_layout(data, start, end, &handles)
    }

    /// Feature lines per baseline aligned to the corridor's point-code
    /// catalog. Groups for codes the baseline does not use are empty.
    /// Returns empty when the stored code association cannot be verified.
    pub fn corridor_baselines(&self) -> Vec<Vec<Vec<Vec<(f64, crate::types::Vector3)>>>> {
        if self.civil_kind() != Some(CivilKind::Corridor) {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| corridor::aligned_baselines(data, start, end, || {
                super::decode::entity_body(self).map(|b| b.texts)
            }))
            .unwrap_or_default()
    }

    /// The corridor's built stations with the subassemblies applied there:
    /// their points, links and shapes with their codes, points as station,
    /// offset and elevation from the baseline. Empty for an unbuilt record
    /// or one that cannot be read whole.
    pub fn corridor_sections(&self) -> Vec<CorridorSection> {
        if self.civil_kind() != Some(CivilKind::Corridor) {
            return Vec::new();
        }
        super::decode::entity_body(self)
            .and_then(|b| corridor::sections(b.data, b.start, b.end, &b.texts, &b.handles()))
            .unwrap_or_default()
    }

    /// The corridor-wide point-code catalog. A baseline can use a subset
    /// of these codes. The catalog is empty when the record cannot be read.
    pub fn corridor_point_codes(&self) -> Vec<String> {
        if self.civil_kind() != Some(CivilKind::Corridor) {
            return Vec::new();
        }
        super::decode::entity_body(self)
            .and_then(|b| corridor::point_codes(b.data, b.start, b.end, &b.texts))
            .unwrap_or_default()
    }

    /// What a corridor defines: settings, surfaces, baselines with
    /// their regions, frequencies, targets and added stations.
    pub fn corridor_definition(&self) -> Option<CorridorDefinition> {
        if self.civil_kind() != Some(CivilKind::Corridor) {
            return None;
        }
        let body = super::decode::entity_body(self)?;
        let mut definition = corridor::definition(body.data, body.start, body.end, &body.texts, &body.handles())?;
        if definition.baselines.iter().any(|b| b.built) {
            create::name_built_corridor(body, &mut definition);
        }
        Some(definition)
    }

    /// Feature-line groups of each Civil 3D corridor baseline, concatenated
    /// in their stored order.
    pub fn corridor_feature_line_groups(&self) -> Vec<Vec<Vec<(f64, crate::types::Vector3)>>> {
        if self.civil_kind() != Some(CivilKind::Corridor) {
            return Vec::new();
        }
        self.main_stream()
            .map(|(data, start, end)| corridor::feature_line_groups(data, start, end))
            .unwrap_or_default()
    }

    /// Geometry and style of a stormwater control entity (`AECC_POND`,
    /// `AECC_UNDERGROUNDSTORAGE` or `AECC_CHANNEL`); see
    /// [`stormwater::StormWater`]. The hydraulic parameters the application
    /// shows for these are not persisted in the record — see the module
    /// notes.
    pub fn stormwater(&self) -> Option<stormwater::StormWater> {
        let kind = match self.dxf_name.as_str() {
            "AECC_POND" => stormwater::StormWaterKind::Pond,
            "AECC_UNDERGROUNDSTORAGE" => stormwater::StormWaterKind::UndergroundStorage,
            "AECC_CHANNEL" => stormwater::StormWaterKind::Channel,
            _ => return None,
        };
        let (data, start, end) = self.main_stream()?;
        let graphic = super::decode::entity_graphic_data(self)?;
        let handles = self.decode().handles;
        stormwater::entity(kind, data, start, end, &graphic, &handles)
    }

    /// Raw record and the bit range of its class body — the record
    /// tooling's content grain (the class body is the record's mapped
    /// payload; the record's final partial byte also carries the
    /// merged stream's tail, which is framing).
    pub fn main_stream(&self) -> Option<(&[u8], usize, usize)> {
        let reader = super::decode::open_entity(self).ok()?;
        let start = usize::try_from(reader.position_in_bits()).ok()?;
        let len = usize::try_from(reader.main_remaining_bits()).ok()?;
        Some((self.raw_dwg_data.as_deref()?, start, start + len))
    }

    /// Geometry a Civil 3D parcel segment (`AECC_PARCEL_SEGMENT`, the
    /// application's lot line) record holds; see
    /// [`parcel_segments::ParcelSegmentGeometry`].
    pub fn parcel_segment_geometry(&self) -> Option<ParcelSegmentGeometry> {
        if self.dxf_name != "AECC_PARCEL_SEGMENT" {
            return None;
        }
        let graphic = super::decode::entity_graphic_data(self)?;
        let (data, start, end) = self.main_stream()?;
        parcel_segments::geometry(&data, start, end, &graphic)
    }

    /// What a segment label (`AECC_PARCEL_SEGMENT_LABEL` or
    /// `AECC_GENERAL_SEGMENT_LABEL`) record maps — the entity it labels
    /// and its style collectors; see
    /// [`segment_labels::SegmentLabel`]. The record's class body after
    /// its state word is unmapped and read past (see the
    /// [module](segment_labels) notes).
    pub fn segment_label(&self) -> Option<SegmentLabel> {
        let kind = match self.dxf_name.as_str() {
            "AECC_PARCEL_SEGMENT_LABEL" => SegmentLabelKind::ParcelSegment,
            "AECC_GENERAL_SEGMENT_LABEL" => SegmentLabelKind::General,
            _ => return None,
        };
        let handles = self.decode().handles;
        let (data, start, end) = self.main_stream()?;
        segment_labels::label(kind, data, start, end, &handles)
    }

    /// Where an attached parcel segment label (`AECC_PARCEL_SEGMENT_LABEL`)
    /// sits: its lot line segment, the fraction along it and its anchor;
    /// see [`segment_labels::ParcelSegmentLabelPlace`].
    pub fn parcel_segment_label_place(&self) -> Option<ParcelSegmentLabelPlace> {
        if self.dxf_name != "AECC_PARCEL_SEGMENT_LABEL" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        segment_labels::parcel_body(data, start, end)
    }

    /// What a schedule table record maps — its table style, the table
    /// it pairs with, and its member rows' references; see
    /// [`segment_labels::SegmentTable`]. The shared table grammar is
    /// read for the parcel segment table (`AECC_PARCEL_SEGMENT_TABLE`)
    /// and, since the vendorread leg, the legend
    /// (`AECC_LEGEND_TABLE`), alignment (`AECC_ALIGNMENT_TABLE`), pipe
    /// structure (`AECC_PIPE_STRUCTURE_TABLE`) and pressure part
    /// (`AECC_PRESSURE_PART_TABLE`) tables of the 2026 sample corpus.
    pub fn segment_table(&self) -> Option<SegmentTable> {
        if !matches!(
            self.dxf_name.as_str(),
            "AECC_PARCEL_SEGMENT_TABLE"
                | "AECC_LEGEND_TABLE"
                | "AECC_ALIGNMENT_TABLE"
                | "AECC_PIPE_STRUCTURE_TABLE"
                | "AECC_PRESSURE_PART_TABLE"
        ) {
            return None;
        }
        let handles = self.decode().handles;
        let (data, start, end) = self.main_stream()?;
        segment_labels::table(data, start, end, &handles)
    }

    /// Where a parcel segment table (`AECC_PARCEL_SEGMENT_TABLE`) sits:
    /// the two anchor points the record's class stream stores, in
    /// drawing units — points the application's table move (an entity
    /// transform) displaces. The map (the parcelstyle4 lane's move
    /// captures, Civil 3D 2027, one `TransformBy` displacement each on
    /// a scratch copy of the corpus's Survey-5b.dwg member table and
    /// Labels-5a.dwg area-table pair, saved by the application): the
    /// first pair sits at bit 190 of the record (the X raw BD — the
    /// 2-bit form word `00`, then the 64 little-endian bytes — with the
    /// Y as a raw 64-bit little-endian double at bit 256, the
    /// byte-aligned slot that follows the 66-bit X), the second pair at
    /// bit 1694 (X) and 1760 (Y) — both pairs displaced by the exact
    /// move vector in the application-saved stages, every other bit of
    /// the record and all reference slots standing, and nothing else of
    /// the drawing changing. The Y slot carries no form word of its
    /// own: the bits at 254/1758 the reader once read as its BD form
    /// word are the X's own biased-exponent bits (byte 7's bits 1 and
    /// 0), `00` only for an X whose exponent bits 4 and 5 are 0 — the
    /// member form's X ≈ 5.2e3 (exponent 1035) reads through them by
    /// coincidence, the pair form's X ≈ 3.0e5 (exponent 1041) reads
    /// `01` and was refused — the lane lbpack15 derivation: the
    /// md5-verified move pair TM2.bak/TM2.dwg displaces the raw Y slot
    /// at 256 by exactly the move's +5 while its first stored bytes
    /// stand, and the unmoved sibling's slot reads identical (the
    /// parcelstyle4 CAPTURE notes' unlock, closed). The X's form word
    /// stays qualified: a foreign X form refuses the pair (`None`).
    /// The member form stores FURTHER anchor pairs past the second
    /// (one per member row, at a 192-bit stride — the move capture's
    /// differing bits); their count is not on record, so those are not
    /// read (the unlock: an application-saved regenerate of a member
    /// table — the parcelstyle4 regenerate stage is pending-blocked on
    /// an application dialog).
    pub fn segment_table_anchor_points(&self) -> Option<[(f64, f64); 2]> {
        if self.dxf_name != "AECC_PARCEL_SEGMENT_TABLE" {
            return None;
        }
        // The anchor pairs sit at the class stream's recorded absolute
        // bit offsets of the raw record (the parcelstyle4 move captures:
        // the application's transform displaced exactly these doubles in
        // both recorded forms, and the corpus's five pair-form copies
        // carry the record bit-identically, so the offsets are the
        // form's, not an instance's).
        let data = self.raw_dwg_data.as_deref()?;
        let bit = |i: usize| -> Option<bool> { Some((data.get(i / 8)? >> (7 - i % 8)) & 1 == 1) };
        // raw-form BD: the 2-bit form word `00`, then the 64 little-endian bytes
        let at = |off: usize| -> Option<f64> {
            if bit(off)? || bit(off + 1)? {
                return None;
            }
            let mut bytes = [0u8; 8];
            for (j, byte) in bytes.iter_mut().enumerate() {
                let mut b = 0u8;
                for k in 0..8 {
                    b = (b << 1) | bit(off + 2 + j * 8 + k)? as u8;
                }
                *byte = b;
            }
            Some(f64::from_le_bytes(bytes))
        };
        // the Y slot: 64 little-endian bytes, byte-aligned after the
        // 66-bit X, no form word of its own
        let slot = |off: usize| -> Option<f64> {
            let mut bytes = [0u8; 8];
            for (j, byte) in bytes.iter_mut().enumerate() {
                let mut b = 0u8;
                for k in 0..8 {
                    b = (b << 1) | bit(off + j * 8 + k)? as u8;
                }
                *byte = b;
            }
            Some(f64::from_le_bytes(bytes))
        };
        Some([(at(190)?, slot(256)?), (at(1694)?, slot(1760)?)])
    }

    /// A general segment label's (`AECC_GENERAL_SEGMENT_LABEL`) class
    /// body in its attached form (or the dragged-off/reversed record's
    /// classification, or the free-standing note form): the ratio and
    /// distance words, the revision and placement bytes, and the
    /// carried scaffold; see
    /// [`segment_labels::GeneralSegmentBody`].
    pub fn general_segment_body(&self) -> Option<GeneralSegmentBody> {
        if self.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        segment_labels::general_body(data, start, end)
    }

    /// The edge id a parcel-segment record carries in its site container's
    /// arrangement (the second BL after the head's tag and residual bits):
    ///
    /// ```text
    /// BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04 (the schema), 6 bits
    ///   (010010, a keyed class head without keys), 128 zero bits, BL 0,
    ///   BL edge
    /// ```
    pub fn parcel_segment_edge(&self) -> Option<i32> {
        if self.dxf_name != "AECC_PARCEL_SEGMENT" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let mut b = Bits::new(data, start, end);
        for want in [80, 0, 80, 80, 0] {
            (b.bit_long()? == want).then_some(())?;
        }
        (b.bit_long()? as u32 == parcel_segments::SCHEMA).then_some(())?;
        (b.bits_value(6)? == 0b010010).then_some(())?;
        b.skip(128)?;
        (b.bit_long()? == 0).then_some(())?;
        b.bit_long()
    }

    /// The references a grading entity (`AECC_GRADING`) record
    /// carries; see [`grading::GradingEntity`].
    pub fn grading(&self) -> Option<GradingEntity> {
        if self.dxf_name != "AECC_GRADING" {
            return None;
        }
        let handles = self.decode().handles;
        let (data, start, end) = self.main_stream()?;
        grading::entity(data, start, end, &handles)
    }
}

impl ToolsetObject {
    /// Civil 3D kind of this dictionary object, `None` for Arch objects.
    pub fn civil_kind(&self) -> Option<CivilObjectKind> {
        object_kind_of(&self.dxf_name)
    }

    /// Points of the drawing's point database (`AECC_POINT_NODE`).
    pub fn cogo_points(&self) -> Vec<CogoPoint> {
        if self.dxf_name != "AECC_POINT_NODE" {
            return Vec::new();
        }
        let decoded = self.decode();
        self.main_stream()
            .map(|(data, start, end)| cogo::points(data, start, end, &decoded.handles, &decoded.strings))
            .unwrap_or_default()
    }

    /// User-defined point property an `AECC_USER_DEFINED_ATTRIBUTE` record
    /// defines.
    pub fn user_property(&self) -> Option<UserProperty> {
        if self.dxf_name != "AECC_USER_DEFINED_ATTRIBUTE" {
            return None;
        }
        let strings = self.decode().strings;
        let (data, start, end) = self.main_stream()?;
        cogo::user_property(data, start, end, &strings)
    }

    /// What a point group (`AECC_POINT_PG`) of the recent form overrides
    /// in its points.
    pub fn point_group_overrides(&self) -> Option<PointGroupOverrides> {
        if self.dxf_name != "AECC_POINT_PG" {
            return None;
        }
        let d = self.decode();
        let (data, start, end) = self.main_stream()?;
        cogo::group_overrides(data, start, end, &d.handles, &d.strings)
    }

    /// The draw order of a point group (`AECC_POINT_PG`) of the form recent
    /// releases write: 0 for the group listed last, the top group highest
    /// (the field the module documentation calls the serial: moving groups
    /// in the application's point group order rewrites it, a new group
    /// takes the next one and so goes on top).
    pub fn point_group_draw_order(&self) -> Option<i32> {
        if self.dxf_name != "AECC_POINT_PG" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        cogo::group_record(data, start, end)?.serial
    }

    /// Numbers of the points a Civil 3D point group (`AECC_POINT_PG`) holds.
    pub fn point_group_numbers(&self) -> Vec<u32> {
        if self.dxf_name != "AECC_POINT_PG" {
            return Vec::new();
        }
        self.main_stream()
            .and_then(|(data, start, end)| cogo::group_numbers(data, start, end))
            .unwrap_or_default()
    }

    /// Site topology a site container or alignment companion
    /// (`AECC_FEATURE_STYLE`) keeps: edges through nodes with the faces on
    /// their sides.
    /// A site container's parcel numbering: `(next manual, next
    /// automatic)` area counters (see `topology::parcel_counters`).
    pub fn parcel_counters(&self) -> Option<(i32, i32)> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        topology::parcel_counters(data, start, end)
    }

    /// The words of a site container the writer carries (see
    /// `topology::container_frame`).
    pub fn container_frame(&self) -> Option<ContainerFrame> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        topology::container_frame(data, start, end)
    }

    pub fn topology(&self) -> Option<Topology> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        topology::topology(data, start, end)
    }

    /// The drawing's feature-line style collection: the child styles the
    /// root `AECC_FEATURE_STYLE` record lists (see
    /// [`topology::style_root`] for the form). The root is one per
    /// drawing, owned by the style tree's feature-styles node; each child
    /// is an `AECC_FEATURE_STYLE` record of this root's. `None` for a
    /// site container or companion (the forms refuse each other) and for
    /// a record whose references or texts do not hold one entry per
    /// child.
    pub fn feature_style_root(&self) -> Option<FeatureStyleRoot> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let words = topology::style_root(data, start, end)?;
        let decoded = self.decode();
        let n = words.len();
        (decoded.handles.len() == n).then_some(())?;
        (decoded.strings.len() >= n + 1).then_some(())?;
        let guids = &decoded.strings[1..=n];
        guids.iter().all(|t| t.len() == 32 && t.chars().all(|c| c.is_ascii_hexdigit())).then_some(())?;
        Some(FeatureStyleRoot {
            children: decoded.handles[..n].to_vec(),
            guids: guids.to_vec(),
            reference_words: words,
        })
    }

    /// The vertices of the edge with id `edge` in a site container
    /// (`AECC_FEATURE_STYLE`) — the corridor-target containers an auto
    /// feature line (`AECC_AUTO_FEATURE_LINE`) names included, whose
    /// count-form or slots-above edges head [`Self::topology`] reads.
    /// `None` when the
    /// record is not a container, its topology does not read, or it keeps
    /// no edge with `edge`'s id.
    pub fn corridor_edge_vertices(&self, edge: i32) -> Option<Vec<TopologyVertex>> {
        let topology = self.topology()?;
        let index = topology.edge_ids.iter().position(|id| *id == edge)?;
        topology.edges.into_iter().nth(index)
    }

    /// The grading solution solids a graded site container
    /// (`AECC_FEATURE_STYLE`) keeps: one parsed ACIS SAB document per
    /// element face that carries a modeler stream, in element order — the
    /// gradings' solution B-reps as the public `ASM BinaryFile4` form
    /// stores them (one `body` per stream, the full topology/geometry
    /// record chain of the public ACIS SAB grammar). The streams are
    /// world-space: on the tutorial corpus the points are the solutions'
    /// drawing coordinates, each inside its drawing's own extents (see
    /// `tests/civil_grading_sab_streams.rs`, the env-gated proof).
    /// The frames around each stream are the container's own elements
    /// walk (see [`Self::topology`] and [`Self::feature_line_topology`]):
    /// nothing is scanned for, and a stream that does not parse to its
    /// end marker refuses the walk as `None`.
    ///
    /// `Some(vec![])` is a container whose elements carry no modeler
    /// stream (an ungraded site); `None` is a container whose elements
    /// section refuses (a parcel site's interaction records) or whose
    /// body is not a site container's. The documents are the raw record
    /// chain, not a B-rep model — naming the solids' semantics is a
    /// follow-up.
    pub fn element_solids(&self) -> Option<Vec<crate::entities::acis::SatDocument>> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        topology::element_solids(data, start, end)
    }

    /// A site container's elevation-point table and element list as its
    /// bits, from the table's next free key to the site graph's gate word
    /// (see [`ElementHead`]). `None` for another class or a list that
    /// refuses.
    pub fn element_bits(&self) -> Option<Vec<bool>> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let (from, to) = topology::element_span(data, start, end)?;
        Some((from..to).map(|i| data[i / 8] >> (7 - i % 8) & 1 != 0).collect())
    }

    /// The heads of a site container's elements, in list order (see
    /// [`ElementHead`]). `None` for another class or a list that refuses.
    pub fn element_heads(&self) -> Option<Vec<ElementHead>> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        topology::element_heads(data, start, end)
    }

    /// The raw modeler streams behind
    /// [`element_solids`](Self::element_solids): the same elements, the
    /// bytes each document was parsed from (each through its end marker).
    /// The typed `ASM BinaryFile4` codec's round-trip proof reads these —
    /// the env-gated corpus comparison in `tests/asm_sab_emit.rs` decodes
    /// and re-emits every stream byte-identically.
    pub fn element_solid_streams(&self) -> Option<Vec<Vec<u8>>> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        topology::element_solid_streams(data, start, end)
    }

    /// The feature-line topology of a site container
    /// (`AECC_FEATURE_STYLE`): one edge per feature line, not split where
    /// lines cross. This reads through [`Self::topology`]: on a site that
    /// gained gradings after it was first written, the record keeps its
    /// grading data between the elevation-point table and the site graph
    /// as elements whose faces' bodies are modeler binary streams, and
    /// `topology` reads each body to its end record, steps over the
    /// elements' own graphs, and lands on the site graph that follows —
    /// the feature lines'. On the six graded tutorial containers
    /// (Grading-3A to Grading-8) the walk ends exactly there (Grading-3A:
    /// 14 edges, ids in the recorded slot order), so the two read the
    /// same graph.
    ///
    /// One limit stays at the record level: a feature line the user
    /// imported (`AeccImpFeatureLine`) keeps no edge word in its own
    /// record, so it decodes to `None` even where the site's graph holds
    /// its edge — handle 0xC88 on the Grading-4 and Grading-5 drawings.
    ///
    /// Parcel sites record two container forms. A parcel site the
    /// application wrote with the standard graph (Parcel-1B: 13 edges,
    /// Parcel-1E: 82, Parcel-3A: 80) reads through this walk. A parcel
    /// site the application stores as interaction pieces keeps no graph
    /// at all — the `BL 0x80000001` gate word never occurs in the
    /// record; after the elevation-point table (whose entries carry the
    /// parcel-site point form 15) the container lists interaction
    /// records (kind 0 elements) and the walk refuses there:
    /// Labels-Parcels `Site` (54 parcels), Parcel-1C/1D/2A/2B/2C. Each
    /// record opens `BL id, BL 0, BL id, BL word` — one per lot line,
    /// `id` the graph containers' edge id in the same slot order, and
    /// `word` an unnamed word (observed 0x304, 0x305, 0x314, 0x315); the
    /// tail of the record, its `0xC0DE0127` marker and raw coordinate
    /// doubles included, is unmapped. The stored pieces' geometry agrees with
    /// the lot lines' own coordinates (56 bit-exact coordinate hits
    /// against the Parcel-2C manifest), so the graph's absence is a
    /// recorded form, not missing data.
    pub fn feature_line_topology(&self) -> Option<Topology> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        self.topology()
    }

    /// The curve cache a survey figure's class-739 satellite record keeps:
    /// the figure's cached vertices (each with its outgoing segment's
    /// bulge), tied to the figure by the record's first body handle. The
    /// satellite is an ordinary site container, so this is a thin view
    /// over [`Self::topology`] — the vertices and bulges of its single
    /// edge (see [`survey::SvFigureCurveCache`]); a container with its
    /// real multi-edge graph, and every other class, reads `None`.
    pub fn svfigure_curve_cache(&self) -> Option<SvFigureCurveCache> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return None;
        }
        let figure = self.decode().handles.first().copied().filter(|h| *h != 0)?;
        survey::curve_cache(&self.topology()?, figure)
    }

    /// Alignments and feature lines a site container (`AECC_FEATURE_STYLE`)
    /// lists, in the order of its topology's edges: the references before
    /// the site that owns it.
    pub fn site_members(&self) -> Vec<u64> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
            return Vec::new();
        }
        let refs = self.decode().handles;
        let Some(site) = refs.iter().position(|h| *h == self.owner.value()) else {
            return Vec::new();
        };
        // An attached lot line's record refers to the container itself.
        let members: Vec<u64> = refs[..site].iter().copied().filter(|h| *h != 0 && *h != self.handle.value()).collect();
        // A graded site lists its elements' references (criteria, styles,
        // groups and gradings) first, then each member followed by a null,
        // then a null and a grading for each grading the site lists there
        // (measured on a pad graded on four sides: 16 edges, the 16 feature
        // lines each followed by a null; the tutorial's Grading-8: 4 edges,
        // 4 feature lines; a site graded at a feature line's corner: two
        // such pairs). The members are the last references that a null
        // follows, one per edge, before those pairs.
        let Some(edges) = self.topology().map(|t| t.edge_ids.len()) else {
            return members;
        };
        if members.len() <= edges {
            return members;
        }
        let mut end = site;
        while end >= 2 && refs[end - 2] == 0 && refs[end - 1] != 0 {
            end -= 2;
        }
        // The pairs follow the last member's null.
        if end == site || end == 0 || refs[end - 1] != 0 {
            end = site;
        }
        let refs = &refs[..end];
        let mut out: Vec<u64> = (0..refs.len().saturating_sub(1))
            .rev()
            .filter(|&i| refs[i] != 0 && refs[i] != self.handle.value() && refs[i + 1] == 0)
            .map(|i| refs[i])
            .take(edges)
            .collect();
        out.reverse();
        out
    }

    /// Target and projection settings of a Civil 3D grading criteria
    /// (`AECC_GRADING_CRITERIA`).
    pub fn grading_criteria(&self) -> Option<GradingCriteria> {
        if self.dxf_name != "AECC_GRADING_CRITERIA" {
            return None;
        }
        let handles = self.decode().handles;
        let (data, start, end) = self.main_stream()?;
        grading::criteria(data, start, end, &handles)
    }

    /// A grading group record (`AECC_GRADING_GROUP`): a site's
    /// root group or a named group of gradings; see
    /// [`grading::GradingGroupRecord`].
    pub fn grading_group(&self) -> Option<GradingGroupRecord> {
        if self.dxf_name != "AECC_GRADING_GROUP" {
            return None;
        }
        let decoded = self.decode();
        let (data, start, end) = self.main_stream()?;
        grading::group_record(data, start, end, &decoded.strings, &decoded.handles)
    }

    /// Profile Locking settings kept in a profile's
    /// `AECC_NOTIFICATIONINFOS` object (one of the objects the profile
    /// references).
    pub fn profile_locking(&self) -> Option<ProfileLocking> {
        if !self.dxf_name.eq_ignore_ascii_case("AECC_NOTIFICATIONINFOS") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        profile::locking(data, start, end)
    }

    /// Content, height and offset of a label text component
    /// (`AECC_LABEL_TEXT_STYLE`).
    pub fn label_text(&self) -> Option<LabelText> {
        if self.dxf_name != "AECC_LABEL_TEXT_STYLE" && self.dxf_name != "AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        labels::text_component(data, start, end)
    }

    /// Display components of a Civil 3D object style, in the order the
    /// style class defines them: every component of the plan view, then the
    /// model view and the other view directions.
    ///
    /// The references are read by the record's own layout; `is_layer` is
    /// not consulted (kept for callers). A style whose block before its
    /// component lists is in neither known form gives no components.
    pub fn display_components(&self, _is_layer: impl Fn(u64) -> bool) -> Vec<DisplayComponent> {
        if self.civil_kind() != Some(CivilObjectKind::Style) {
            return Vec::new();
        }
        let handles = self.decode().handles;
        self.main_stream()
            .map(|(data, start, end)| style::components(data, start, end, &handles))
            .unwrap_or_default()
    }

    /// The [display components](Self::display_components) of a style for one
    /// view direction, empty when the class draws nothing in it.
    pub fn display_components_in(&self, view: ViewDirection) -> Vec<DisplayComponent> {
        if self.civil_kind() != Some(CivilObjectKind::Style) {
            return Vec::new();
        }
        let handles = self.decode().handles;
        self.main_stream()
            .map(|(data, start, end)| style::components_in(data, start, end, &handles, view))
            .unwrap_or_default()
    }

    /// Plotted fixed length and angle (radians, to the anchor's direction)
    /// of a Civil 3D label line component, read by its fields; `None` for a
    /// dragged-state copy that shows the copied component's values.
    pub fn label_line(&self) -> Option<(f64, f64)> {
        self.label_component_fields(true)?.0.line_shown()
    }

    /// Whether a label style component (text, line, tick, ...) is shown;
    /// `true` when the record does not say.
    pub fn label_component_visible(&self) -> bool {
        // A label style (the collector) is not a component and has no
        // component visibility.
        if !self.dxf_name.starts_with("AECC_LABEL_") || self.dxf_name == "AECC_LABEL_COLLECTOR_STYLE" {
            return true;
        }
        self.main_stream()
            .and_then(|(data, start, end)| labels::component_visible(data, start, end))
            .unwrap_or(true)
    }

    /// Plotted height of a Civil 3D profile view band.
    pub fn band_height(&self) -> Option<f64> {
        if !(self.dxf_name.starts_with("AECC_PROFILE_VIEW_") && self.dxf_name.ends_with("_BAND_STYLE")) {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        style::setting(data, start, end, style::BAND_HEIGHT).filter(|v| *v > 0.0)
    }

    /// Block and plotted size of a Civil 3D label tick style.
    pub fn label_tick(&self) -> Option<(u64, f64)> {
        if self.dxf_name != "AECC_LABEL_TICK_STYLE" {
            return None;
        }
        // The block is the style's last non-null reference.
        let block = self.decode().handles.iter().rev().copied().find(|h| *h != 0)?;
        let (data, start, end) = self.main_stream()?;
        Some((block, style::tick_size(data, start, end)?))
    }

    /// Axis intervals, tick sizes and text heights of a Civil 3D profile
    /// view, section view or mass haul view style.
    pub fn profile_view_axes(&self) -> Option<ViewAxes> {
        if !matches!(self.dxf_name.as_str(), "AECC_PROFILE_VIEW_STYLE" | "AECC_SECTION_VIEW_STYLE" | "AECC_MASS_HAUL_VIEW_STYLE") {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        style::view_axes(data, start, end)
    }

    /// The title and the axes (left, right, top, bottom) of a profile view,
    /// section view or mass haul view style; text styles as handles.
    pub fn view_texts(&self) -> Option<(ProfileViewTitle, [ProfileViewAxisStyle; 4])> {
        let section = match self.dxf_name.as_str() {
            "AECC_PROFILE_VIEW_STYLE" | "AECC_MASS_HAUL_VIEW_STYLE" => false,
            "AECC_SECTION_VIEW_STYLE" => true,
            _ => return None,
        };
        let (data, start, end) = self.main_stream()?;
        style::view_texts(data, start, end, &self.decode().handles, section)
    }

    /// The axis a mass haul view style (`AECC_MASS_HAUL_VIEW_STYLE`) draws at
    /// volume 0, between its top and its bottom one.
    pub fn mass_haul_middle_axis(&self) -> Option<ProfileViewAxisStyle> {
        if self.dxf_name != "AECC_MASS_HAUL_VIEW_STYLE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        style::middle_axis(data, start, end, &self.decode().handles)
    }

    /// The settings of a profile view style: the graph's title,
    /// exaggeration and direction, its grid and its four axes (see
    /// [`ProfileViewStyleSettings`]); text styles as handles.
    pub fn profile_view_style_settings(&self) -> Option<ProfileViewStyleSettings> {
        if self.dxf_name != "AECC_PROFILE_VIEW_STYLE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        style::view_style_settings(data, start, end, &self.decode().handles)
    }

    /// Point style of a Civil 3D marker style (`AECC_ROADWAYMARKER_STYLE`).
    pub fn marker(&self) -> Option<Marker> {
        if self.dxf_name != "AECC_ROADWAYMARKER_STYLE" && self.dxf_name != "AECC_POINT_STYLE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        style::marker(data, start, end)
    }

    /// Codes of a Civil 3D code set style (`AECC_ROADWAY_STYLE_SET`) with
    /// the style each one draws with: point codes map to marker styles, link
    /// codes to link styles and area codes to shape styles. The record's
    /// class data lists its default and code entries (see
    /// `style::code_set_entries`); each has five references (material,
    /// style, label style, feature line style, blank) and each code four
    /// strings (code, name, description, blank).
    pub fn code_set(&self) -> Vec<(String, u64)> {
        self.code_set_parts().1
    }

    /// Default styles of a Civil 3D code set style: for uncoded markers,
    /// links and shapes, then for codes the set does not list.
    pub fn code_set_defaults(&self) -> Vec<u64> {
        self.code_set_parts().0
    }

    /// The feature line styles a code set style gives: for the codes it
    /// does not list, and by code (0 for none).
    pub(in crate::classes::aec::civil) fn code_set_feature_line_styles(&self) -> Option<(u64, std::collections::BTreeMap<String, u64>)> {
        let (defaults, codes) = self.code_set_references(3);
        // Markers, links and shapes without a code, then those not listed.
        Some((*defaults.get(3)?, codes.into_iter().collect()))
    }

    fn code_set_parts(&self) -> (Vec<u64>, Vec<(String, u64)>) {
        self.code_set_references(1)
    }

    /// The reference `which` of the five of each default and code entry.
    fn code_set_references(&self, which: usize) -> (Vec<u64>, Vec<(String, u64)>) {
        if self.dxf_name != "AECC_ROADWAY_STYLE_SET" {
            return (Vec::new(), Vec::new());
        }
        let Some((defaults, codes)) = self.main_stream().and_then(|(data, start, end)| style::code_set_entries(data, start, end)) else {
            return (Vec::new(), Vec::new());
        };
        let decoded = self.decode();
        // The groups follow the owned children (a collection's styles).
        let refs: Vec<u64> = self.typed_handles().into_iter().skip_while(|r| r.1 == 2).map(|r| r.0).collect();
        let groups: Vec<&[u64]> = refs.chunks(5).filter(|g| g.len() == 5).collect();
        let strings = &decoded.strings;
        let Some(first) = strings.len().checked_sub(4 * codes) else {
            return (Vec::new(), Vec::new());
        };
        if groups.len() < defaults + codes {
            return (Vec::new(), Vec::new());
        }
        let entries = strings[first..].chunks(4).zip(&groups[defaults..]).map(|(c, group)| (c[0].clone(), group[which])).collect();
        (groups[..defaults].iter().map(|g| g[which]).collect(), entries)
    }

    /// The class data fields of a label collector (`collector`), text
    /// component, property-field text (the
    /// `AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE`, with its own trailing
    /// block) or iterator component style, the index of its own
    /// reference and its texts after the key texts.
    pub(in crate::classes::aec::civil) fn label_fields(&self, collector: bool) -> Option<(label_style::LabelFields, usize, usize)> {
        let (data, start, end) = self.main_stream()?;
        let (class, own_ref, text_keys) = style::class_layout(data, start, end)?;
        let fields = match self.dxf_name.as_str() {
            "AECC_LABEL_COLLECTOR_STYLE" if collector => label_style::LabelFields::read(data, class, end, true)?,
            "AECC_LABEL_TEXT_STYLE" if !collector => label_style::LabelFields::read(data, class, end, false)?,
            "AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE" if !collector => label_style::LabelFields::read_propfield(data, class, end)?,
            "AECC_LABEL_TEXT_ITERATOR_STYLE" if !collector => label_style::LabelFields::read_iterator(data, class, end, false)?,
            "AECC_LABEL_TEXT_ITERATOR_CURVE_OR_SPIRAL_STYLE" if !collector => label_style::LabelFields::read_iterator(data, class, end, true)?,
            _ => return None,
        };
        Some((fields, own_ref, text_keys))
    }

    /// Settings of a label style (`AECC_LABEL_COLLECTOR_STYLE`):
    /// visibility, layer, text style, behavior, plan readability, leader
    /// and dragged state, each `Some` when the style overrides the label
    /// style defaults.
    pub fn label_style_settings(&self) -> Option<LabelStyleSettings> {
        let (fields, own, _) = self.label_fields(true)?;
        let refs: Vec<u64> = self.typed_handles().into_iter().skip(own).map(|r| r.0).collect();
        Some(fields.settings(&refs))
    }

    /// Text components a label style lists (their handles), in order.
    pub fn label_style_components(&self) -> Vec<u64> {
        let Some((_, own, _)) = self.label_fields(true) else {
            return Vec::new();
        };
        let refs: Vec<u64> = self.typed_handles().into_iter().skip(own + label_style::BASE_REFS).map(|r| r.0).collect();
        // Three lists of the components and a closing null reference.
        let n = refs.len().saturating_sub(1) / 3;
        refs[..n].to_vec()
    }

    /// The fields of a line (`line`) or block component and where its
    /// references and texts start.
    pub(in crate::classes::aec::civil) fn label_component_fields(&self, line: bool) -> Option<(label_style::LabelFields, usize, usize)> {
        (self.dxf_name == if line { "AECC_LABEL_RADIAL_LINE_STYLE" } else { "AECC_LABEL_BLOCK_STYLE" }).then_some(())?;
        let (data, start, end) = self.main_stream()?;
        let (class, own_ref, text_keys) = style::class_layout(data, start, end)?;
        Some((label_style::LabelFields::read_component(data, class, end, line)?, own_ref, text_keys))
    }

    /// Id and name (under a text id) of a label style component.
    fn label_component_head(&self) -> Option<(u32, Option<String>)> {
        let (data, start, end) = self.main_stream()?;
        let mut b = Bits::new(data, start, end);
        b.bit_short()?;
        let id = b.bit_long()? as u32;
        Some((id, (id & 0x8000_0000 != 0).then(|| self.decode().strings.first().cloned()).flatten()))
    }

    /// The fields of a tick (`tick`) or direction arrow component.
    pub(in crate::classes::aec::civil) fn label_mark_fields(&self, tick: bool) -> Option<(label_style::LabelFields, usize, usize)> {
        (self.dxf_name == if tick { "AECC_LABEL_TICK_STYLE" } else { "AECC_LABEL_VECTOR_ARROW_STYLE" }).then_some(())?;
        let (data, start, end) = self.main_stream()?;
        let (class, own_ref, text_keys) = style::class_layout(data, start, end)?;
        Some((label_style::LabelFields::read_mark(data, class, end, tick)?, own_ref, text_keys))
    }

    /// A label style's tick component (`AECC_LABEL_TICK_STYLE`).
    pub fn label_tick_component(&self) -> Option<LabelTickComponent> {
        let (fields, own, _) = self.label_mark_fields(true)?;
        let refs: Vec<u64> = self.typed_handles().into_iter().skip(own).map(|r| r.0).collect();
        let (id, name) = self.label_component_head()?;
        fields.tick_component(id, name, &refs)
    }

    /// A label style's direction arrow component
    /// (`AECC_LABEL_VECTOR_ARROW_STYLE`).
    pub fn label_arrow_component(&self) -> Option<LabelArrowComponent> {
        let (fields, _, _) = self.label_mark_fields(false)?;
        let (id, name) = self.label_component_head()?;
        fields.arrow_component(id, name)
    }

    /// A label style's line component (`AECC_LABEL_RADIAL_LINE_STYLE`).
    pub fn label_line_component(&self) -> Option<LabelLineComponent> {
        let (fields, own, _) = self.label_component_fields(true)?;
        let refs: Vec<u64> = self.typed_handles().into_iter().skip(own).map(|r| r.0).collect();
        let (id, name) = self.label_component_head()?;
        fields.line_component(id, name, &refs)
    }

    /// A label style's block component (`AECC_LABEL_BLOCK_STYLE`).
    pub fn label_block_component(&self) -> Option<LabelBlockComponent> {
        let (fields, own, _) = self.label_component_fields(false)?;
        let refs: Vec<u64> = self.typed_handles().into_iter().skip(own).map(|r| r.0).collect();
        let (id, name) = self.label_component_head()?;
        fields.block_component(id, name, &refs)
    }

    /// A label style's text iterator component
    /// (`AECC_LABEL_TEXT_ITERATOR_STYLE`,
    /// `AECC_LABEL_TEXT_ITERATOR_CURVE_OR_SPIRAL_STYLE`).
    pub fn label_iterator_component(&self) -> Option<LabelIteratorComponent> {
        self.dxf_name.starts_with("AECC_LABEL_TEXT_ITERATOR").then_some(())?;
        let (iterates, spiral_contents) = self.label_fields(false)?.0.iterator()?;
        Some(LabelIteratorComponent { text: self.label_text_component()?, iterates, spiral_contents })
    }

    /// A label style's text component (`AECC_LABEL_TEXT_STYLE`, the
    /// property-field text style `AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE`
    /// of the same class-data form; the text settings of an iterator).
    pub fn label_text_component(&self) -> Option<LabelTextComponent> {
        let (fields, own, text_keys) = self.label_fields(false)?;
        let refs: Vec<u64> = self.typed_handles().into_iter().skip(own).map(|r| r.0).collect();
        let (data, start, end) = self.main_stream()?;
        let mut b = Bits::new(data, start, end);
        b.bit_short()?;
        let id = b.bit_long()? as u32;
        let strings = self.decode().strings;
        let text_id = |id: u32| id & 0x8000_0000 != 0;
        let own_texts = if text_id(id) { 2 } else { 1 };
        let name = text_id(id).then(|| strings.first().cloned()).flatten();
        let anchor = fields.text_component(id, None, &refs, None)?.anchor_component;
        let anchor_name = text_id(anchor).then(|| strings.get(own_texts + text_keys).cloned()).flatten();
        fields.text_component(id, name, &refs, anchor_name)
    }

    /// `(minor, major)` contour intervals of a Civil 3D surface style.
    pub fn surface_contour_intervals(&self) -> Option<(f64, f64)> {
        if self.dxf_name != "AECC_SURFACE_STYLE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        style::contour_intervals(data, start, end)
    }

    /// The watershed label-style reference of a Civil 3D surface style
    /// (`AECC_SURFACE_STYLE`, the settings key `0x0F00B44D`): the
    /// application's `SurfaceWatershedStyle.LabelStyleId`. `Some(None)`
    /// when the style carries the key with reference 0 — the unassigned
    /// form, on which the application's `LabelStyleName` read throws —
    /// `Some(Some(handle))` when a label style is assigned, and `None`
    /// when the record is not a surface style whose keys this crate
    /// reads. The reference sits at the key's position among the keys
    /// that take a reference; the application re-orders the key list on
    /// every save, so the position moves and the key does not.
    pub fn surface_watershed_label_style(&self) -> Option<Option<u64>> {
        if self.dxf_name != "AECC_SURFACE_STYLE" {
            return None;
        }
        let (data, start, end) = self.main_stream()?;
        let (preceding, keys) = style::style_keys(data, start, end)?;
        let position = keys
            .iter()
            .filter(|(key, _)| KeyValue::has_reference(*key))
            .position(|(key, _)| *key == WATERSHED_LABEL_STYLE_KEY)?;
        let refs = self.typed_handles();
        let (handle, _) = refs.get(preceding + position)?;
        Some((*handle != 0).then_some(*handle))
    }

    /// The name of a label style (`AECC_LABEL_COLLECTOR_STYLE`): the
    /// record's own first text, the name the styles collection carries
    /// for it (`None` for a record of another class, a style without
    /// texts, or one whose first text is empty — an unnamed collection).
    pub fn label_style_name(&self) -> Option<String> {
        if self.dxf_name != "AECC_LABEL_COLLECTOR_STYLE" {
            return None;
        }
        let name = self.decode().strings.into_iter().next()?;
        (!name.is_empty()).then_some(name)
    }

    /// Number fields of a pipe network part definition
    /// (`AECC_NETWORK_PART_DEF`): sizes, thicknesses and the like.
    pub fn network_part_fields(&self) -> Vec<PartField> {
        if self.dxf_name != "AECC_NETWORK_PART_DEF" {
            return Vec::new();
        }
        let strings = self.decode().strings;
        self.main_stream()
            .map(|(data, start, end)| network::part_fields(data, start, end, &strings))
            .unwrap_or_default()
    }

    /// UTF-16 texts a style's settings keys hold inline (label formats and
    /// the like), in key order; empty for a record that is not a style or
    /// whose settings do not read.
    pub fn inline_strings(&self) -> Vec<String> {
        self.main_stream()
            .and_then(|(data, start, end)| style::key_texts(data, start, end))
            .unwrap_or_default()
    }

    /// Raw record and the bit range of its class body — the record
    /// tooling's content grain (the class body is the record's mapped
    /// payload; the record's final partial byte also carries the
    /// merged stream's tail, which is framing).
    pub fn main_stream(&self) -> Option<(&[u8], usize, usize)> {
        let objects = crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader::new(
            Vec::new(),
            self.raw_dwg_version.unwrap_or(crate::types::DxfVersion::AC1032),
            Default::default(),
        )
        .ok()?;
        let raw = self.raw_dwg_data.as_deref()?;
        let (type_code, mut reader) = objects.read_raw_record(raw, self.raw_dwg_handle_bits).ok()?;
        reader.set_ref_handle(self.handle.value());
        objects.read_common_non_entity_data(&mut reader, type_code);
        let start = usize::try_from(reader.position_in_bits()).ok()?;
        let len = usize::try_from(reader.main_remaining_bits()).ok()?;
        Some((raw, start, start + len))
    }
}

/// Where a parcel's own fields start in its class body (see
/// [`ToolsetEntity::parcel_fields`]): the schema word after the class
/// header gates the prefix.
pub(crate) fn parcel_fields_offset(data: &[u8], start: usize, end: usize) -> Option<usize> {
    let mut b = Bits::new(data, start, end);
    match alignment::class_header(&mut b)? {
        alignment::KEYED => {
            for _ in 0..b.bits_value(8)? {
                alignment::key(&mut b)?;
            }
            b.bit_long()?;
            b.pos += 121;
            Some(b.pos)
        }
        // Civil 3D 2013: no keys.
        0b01_0010 => Some(b.pos + 128),
        // Older words open their prefix with a raw 32-bit head word whose
        // top byte gates what follows: `0x02` carries the 2013 prefix (four
        // raw longs) behind the head; `0x05` carries a keyed block — 8-bit
        // key count, keys (see [`alignment::key`]), a closing `BL`, then
        // the same 121 bits the keyed word carries. Either way the body
        // must validate to the record's exact end.
        _ => {
            let kind = b.raw_long()? as u32 >> 24;
            let at = match kind {
                0x02 => b.pos + 128,
                0x05 => {
                    for _ in 0..b.bits_value(8)? {
                        alignment::key(&mut b)?;
                    }
                    b.bit_long()?;
                    b.pos + 121
                }
                _ => return None,
            };
            parcel_body_ok(data, at, end).map(|_| at)
        }
    }
}

/// The word after a parcel's label location: 80 or 112, with 0x80 added
/// while its area label is pinned (measured: Label Is Pinned True writes
/// 112 as 240 and the label location into the pinned 3BD before it).
fn parcel_word(word: i32) -> bool {
    matches!(word & !0x80, 80 | 112)
}

/// Whether a full parcel body parses at `at` (see
/// [`ToolsetEntity::parcel_fields`] for the grammar): the label location
/// twice over, a face list, and the closing word to the record's exact end.
fn parcel_body_ok(data: &[u8], at: usize, end: usize) -> Option<()> {
    let mut b = Bits::new(data, at, end);
    b.bit_long()?;
    for _ in 0..3 {
        b.bit_double()?.is_finite().then_some(())?;
    }
    let (x, y, z) = (b.bit_double()?, b.bit_double()?, b.bit_double()?);
    (x.is_finite() && y.is_finite()).then_some(())?;
    (parcel_word(b.bit_long()?) && b.bit_long()? == 1).then_some(())?;
    (b.bit_double()? == x && b.bit_double()? == y && b.bit_double()? == z).then_some(())?;
    (b.bit_long()? == 2).then_some(())?;
    let n = b.bit_long()?;
    (1..=64).contains(&n).then_some(())?;
    for _ in 0..n {
        b.bit_long()?;
    }
    (b.bit_long()? == 0).then_some(())?;
    (b.bit()? == false).then_some(())?;
    (b.bit_short()? == 0x04BE).then_some(())?;
    (b.remaining() == 0).then_some(())
}

#[cfg(test)]
mod parcel_word_tests {
    use super::*;

    fn record(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    /// Word 3, head 0x02040810: four raw longs, body at +160 (the shape of
    /// the Labels-Parcels word-2 records), parcel 25 at (100.5, -2.5).
    const WORD3_HEAD02: (&str, usize) = (
        "542541508045f02100c4020100b8ca4000390a4000394a4000398a4000119a8000000000020594000000000000001302541010000000000081650000000000000004c0902404e804000085f020",
        613,
    );

    /// Word 4, head 0x05040840: a ref key and a date key, closing `BL` 16,
    /// 121 bits, body at +303 (the Labels-Parcels re-save form).
    const WORD4_HEAD05: (&str, usize) = (
        "542541508045f02101100201014081010000407c40005800000000000000011000000000000000000000000000000023350000000000040b28000000000000002604a82020000000000102ca000000000000000981204809d00800010be040",
        756,
    );

    /// Word 0, head 0x050408f8: four keys (ref, long, date, ref), body at
    /// +373 (Parcel-1E's re-saved STANDARD parcels).
    const WORD0_HEAD05_4KEYS: (&str, usize) = (
        "542541508045f021003e0201014101010000403e00000607c4000580000000000000000048000044400000000000000000000000000000008cd40000000000102ca0000000000000009812a0808000000000040b28000000000000002604812027402000042f8100",
        826,
    );

    /// Word 2 with an unmapped head word: not admitted.
    const WORD2_HEAD_UNKNOWN: (&str, usize) = (
        "542541508045f0210090020100519a8000000000020594000000000000001302541010000000000081650000000000000004c0902404e804000085f020",
        485,
    );

    #[test]
    fn an_older_word_with_a_type_02_head_reads_the_2013_prefix_behind_it() {
        let (hex, bits) = WORD3_HEAD02;
        let data = record(hex);
        assert_eq!(parcel_fields_offset(&data, 0, bits), Some(74 + 160));
    }

    #[test]
    fn an_older_word_with_a_type_05_head_reads_keys_then_121_bits() {
        let (hex, bits) = WORD4_HEAD05;
        let data = record(hex);
        assert_eq!(parcel_fields_offset(&data, 0, bits), Some(74 + 303));
    }

    #[test]
    fn a_type_05_head_with_four_keys_lands_past_them() {
        let (hex, bits) = WORD0_HEAD05_4KEYS;
        let data = record(hex);
        assert_eq!(parcel_fields_offset(&data, 0, bits), Some(74 + 373));
    }

    #[test]
    fn an_unmapped_head_word_reads_none() {
        let (hex, bits) = WORD2_HEAD_UNKNOWN;
        let data = record(hex);
        assert_eq!(parcel_fields_offset(&data, 0, bits), None);
    }

    #[test]
    fn a_head_whose_body_fails_validation_reads_none() {
        // The keyed form parses, but the 0x04BE closing word of the body is
        // broken, so the record is not admitted.
        let (hex, bits) = WORD4_HEAD05;
        let mut data = record(hex);
        let last = data.len() - 1;
        data[last] ^= 0x10;
        assert_eq!(parcel_fields_offset(&data, 0, bits), None);
    }
}

#[cfg(test)]
mod pvi_reader_tests {
    use super::*;
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::io::dwg::DwgReader;
    use crate::types::Handle;
    use crate::CadDocument;

    fn entity(doc: &CadDocument, h: Handle) -> ToolsetEntity {
        match doc.get_entity(h) {
            Some(EntityType::Extended(e)) => match &e.data {
                ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    /// One label's (key, typed value) pairs as an order-free multiset
    /// (the application's per-save key rewrite compares without their
    /// order; the alignment capture tests' helper of the same name).
    fn keys_order_free(l: &LabelGroupLabel) -> Vec<(u32, String)> {
        let mut pairs: Vec<(u32, String)> = l.node.keys.iter().map(|(k, v)| (*k, format!("{v:?}"))).collect();
        pairs.sort();
        pairs
    }

    /// The pfgrade captures (the `userclicks5` stages, gated by
    /// `PFGRADE_CAP_DIR`): every stage's surviving PVI group decodes
    /// through the typed reader field for field against the generic
    /// `label_group_record`, and the decode rebuilds through
    /// `add_valignment_pvi_label_group` in a fresh copy of the same
    /// stage into the record it was read from, bit for bit over the
    /// class body. The reader accepts both key orders it meets — P1's
    /// created groups equal the writer's captured form verbatim, and
    /// P2's re-saved groups equal it with each label's (key, value)
    /// pairs compared order-free: the application rewrites each loaded
    /// record's label keys into its internal order on save (keys
    /// `0x100FC32` / `0x100FC33` / `0x1A00FF1A` — their meaning is
    /// carried, not named; either order reopens).
    #[test]
    fn the_pfgrade_stages_read_through_the_typed_pvi_reader() {
        let Some(dir) = std::env::var_os("PFGRADE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        // (1) every stage's records (P4 holds none).
        for (name, count) in
            [("P0_pfgrade_0.dwg", 1), ("P1_pfgrade_1.dwg", 4), ("P2_pfgrade_2.dwg", 4), ("P3_pfgrade_3.dwg", 3)]
        {
            let doc = open(name);
            let mut fresh = open(name);
            let mut n = 0;
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != "AECC_VALIGNMENT_PVI_LABEL_GROUP" {
                    continue;
                }
                let handle = x.common.handle.value();
                let (record, start, end) = a.label_group_record_at().unwrap();
                // (2) the typed decode, field for field against the
                // generic record.
                let g = a.pvi_label_group().unwrap_or_else(|| panic!("{name} {handle:#x}: the typed reader decodes"));
                assert_eq!(g.labels, record.labels, "{name} {handle:#x}: the typed labels");
                assert_eq!(g.keys, record.settings.keys, "{name} {handle:#x}: the typed settings' keys");
                assert_eq!(g.words, record.settings.words, "{name} {handle:#x}: the typed words");
                assert_eq!(g.doubles, record.settings.doubles, "{name} {handle:#x}: the typed doubles");
                assert_eq!(g.stagger, record.settings.stagger, "{name} {handle:#x}: the typed stagger");
                assert_eq!(g.class_run.bytes, record.residual, "{name} {handle:#x}: the typed class run");
                assert_eq!(g.class_run.bits, record.residual_bits, "{name} {handle:#x}: the typed class run's bit count");
                // (3) both key orders: P1's created groups are the
                // captured storage order verbatim; P2's re-saved
                // groups carry the application's internal order — the
                // same pairs, order-free.
                if name == "P1_pfgrade_1.dwg" && [0x2982_u64, 0x2983, 0x2984].contains(&handle) {
                    assert_eq!(g, PviLabelGroup::new(), "{handle:#x}: P1's created group is the captured form");
                }
                if name == "P2_pfgrade_2.dwg" && handle == 0x2983 {
                    let f = PviLabelGroup::new();
                    assert_eq!(g.labels.len(), f.labels.len(), "P2 0x2983: the labels' count");
                    for (i, (lg, lf)) in g.labels.iter().zip(f.labels.iter()).enumerate() {
                        assert_eq!(lg.node.head, lf.node.head, "P2 0x2983: label {i}'s node head");
                        assert_eq!(lg.node.ids, lf.node.ids, "P2 0x2983: label {i}'s key ids");
                        assert_eq!(lg.overrides, lf.overrides, "P2 0x2983: label {i}'s overrides");
                        assert_eq!(keys_order_free(lg), keys_order_free(lf), "P2 0x2983: label {i}'s keys, order-free");
                    }
                    assert_eq!(g.keys, f.keys, "P2 0x2983: the settings' keys");
                    assert_eq!(g.words, f.words, "P2 0x2983: the words");
                    assert_eq!(g.doubles, f.doubles, "P2 0x2983: the doubles");
                    assert_eq!(g.stagger, f.stagger, "P2 0x2983: the stagger");
                    assert_eq!(g.class_run, f.class_run, "P2 0x2983: the class run");
                }
                // (4) the rebuild through the writer: the rebuilt
                // record equals the decoded record and re-encodes bit
                // for bit over the source's class body.
                let h = add_valignment_pvi_label_group(&mut fresh, Handle::new(0x1DED), Handle::new(0x14FC), Handle::new(0x1F84), None, &g).unwrap();
                let rebuilt = entity(&fresh, h).label_group_record_at().unwrap().0;
                assert_eq!(rebuilt, record, "{name} {handle:#x}: the rebuilt record");
                let out = rebuilt.encoded();
                let raw = a.raw_dwg_data.as_deref().unwrap_or(&[]);
                for i in 0..(end - start) {
                    assert_eq!(
                        (out[i / 8] >> (7 - (i % 8))) & 1,
                        (raw[(start + i) / 8] >> (7 - ((start + i) % 8))) & 1,
                        "{name} {handle:#x}: the decode rebuilds bit for bit"
                    );
                }
                n += 1;
            }
            assert_eq!(n, count, "{name}: the stage's PVI record count");
        }
    }
}
