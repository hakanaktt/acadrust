//! Classes, the root tree node, and the record writer every civil writer
//! shares.

use super::super::bits::Bits;
use crate::classes::aec::{ToolsetEntity, ToolsetObject};
use crate::classes::toolset::toolset_of;
use crate::classes::{DxfClass, ProxyFlags, Toolset};
use crate::entities::{EntityCommon, EntityType, ExtendedEntity, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_writers::aux_header_writer::dwg_internal_version;
use crate::io::dwg::dwg_stream_writers::{object_writer::DwgObjectWriter, DwgMergedWriter};
use crate::io::dwg::DwgWriter;
use crate::objects::ObjectType;
use crate::types::{DxfVersion, Handle};
use crate::CadDocument;

/// Version word that opens every civil record body.
pub(super) const VERSION: i16 = 0x04BE;

/// Key of a node in the root tree node.
pub(super) const KEY_POINT_GROUPS: i32 = 32;
pub(super) const KEY_POINTS: i32 = 34;
pub(super) const KEY_ALL_POINTS_QUERY: i32 = 75;

/// Name of the root tree node in the named objects dictionary.
const ROOT: &str = "Root";
/// The root's texts. The second names a collection the reference
/// application keeps under the root; it is the same in every sample.
const ROOT_STRINGS: [&str; 2] = ["", "Pipe Network Interference Set Collection"];

struct Class {
    dxf: &'static str,
    cpp: &'static str,
    module: &'static str,
    proxy_flags: u16,
    entity: bool,
}

/// Civil classes a writer registers, with the class table values the
/// reference application gives them. The application name is only the
/// module name; the application accepts it (see docs/civil-write.md).
const CLASSES: &[Class] = &[
    Class { dxf: "AECC_TREE_NODE", cpp: "AeccDbTreeNode", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_POINT_NODE", cpp: "AeccDbPointsNode", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_POINT_GROUP_NODE", cpp: "AeccDbPointGroupsNode", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_POINT_PG", cpp: "AeccDbPG", module: "AeccLand130", proxy_flags: 0x37d, entity: false },
    Class { dxf: "AECC_QUERY_STATEMENT", cpp: "AeccDbQueryStatement", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_SETTINGS_NODE", cpp: "AeccDbSettingsNode", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_CLASS_NODE", cpp: "AeccDbClassNode", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ROOT_SETTINGS_NODE", cpp: "AeccDbRootSettingsNode", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_USER_DEFINED_ATTRIBUTE_CLASSIFICATION", cpp: "AeccDbUserDefinedAttributeClassification", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_USER_DEFINED_ATTRIBUTE", cpp: "AeccDbUserDefinedAttribute", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_POINT_STYLE", cpp: "AeccDbPointStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ALIGNMENT_STYLE", cpp: "AeccDbAlignmentStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ALIGNMENT_PARCEL_NODE", cpp: "AeccDbAlignmentParcelNode", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_FEATURE_STYLE", cpp: "AeccDbFeatureStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILE_STYLE", cpp: "AeccDbVAlignmentStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_VALIGNMENT_STYLE_EXTENSION", cpp: "AeccDbVAlignmentStyleExtension", module: "AeccLand130", proxy_flags: 0x77c, entity: false },
    Class { dxf: "AECC_PARCEL_NODE", cpp: "AeccDbParcelNode", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PARCEL_STYLE", cpp: "AeccDbParcelStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_FEATURELINE_STYLE", cpp: "AeccDbFeatureLineStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_FEATURE_LINE", cpp: "AeccDbFeatureLine", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_AUTO_CORRIDOR_FEATURE_LINE", cpp: "AeccDbAutoCorridorFeatureLine", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_GENERAL_SEGMENT_LABEL", cpp: "AeccDbGeneralLabel", module: "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SURFACE_SLOPE_LABEL", cpp: "AeccDbSurfaceSlopeLabel", module: "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SURFACE_ELEVATION_LABEL", cpp: "AeccDbSurfaceElevLabel", module: "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PARCEL", cpp: "AeccDbFace", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SVFIGURE_STYLE", cpp: "AeccDbSvFigureStyle", module: "AeccSurvey130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_SVFIGURE", cpp: "AeccDbSvFigure", module: "AeccSurvey130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PARCEL_SEGMENT", cpp: "AeccDbLotLine", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PARCEL_SEGMENT_TABLE", cpp: "AeccDbParcelSegmentTable", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PARCEL_SEGMENT_LABEL", cpp: "AeccDbParcelSegmentLabel", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PARCEL_FACE_LABEL", cpp: "AeccDbParcelFaceLabel", module: "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SURFACE_STYLE", cpp: "AeccDbSurfaceStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_TIN_SURFACE", cpp: "AeccDbSurfaceTin", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_GRID_SURFACE", cpp: "AeccDbSurfaceGrid", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT", cpp: "AeccDbAlignment", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_NETWORK", cpp: "AeccDbNetwork", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_STRUCTURE", cpp: "AeccDbStructure", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PIPE", cpp: "AeccDbPipe", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PIPE_LABEL", cpp: "AeccDbPipeLabel", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_STRUCTURE_LABEL", cpp: "AeccDbStructureLabel", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PIPE_PROFILE_LABEL", cpp: "AeccDbPipeProfileLabel", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SPANNING_PIPE_LABEL", cpp: "AeccDbSpanningPipeLabel", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_STRUCTURE_PROFILE_LABEL", cpp: "AeccDbStructureProfileLabel", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_NETWORK_PART_CONNECTOR", cpp: "AeccDbNetworkPartConnector", module: "AeccNetwork130", proxy_flags: 0x81, entity: true },
    Class { dxf: "AECC_NETWORK_PART_DEF", cpp: "AeccDbNetworkPartDef", module: "AeccNetwork130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PIPE_STYLE", cpp: "AeccDbPipeStyle", module: "AeccNetwork130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_STUCTURE_STYLE", cpp: "AeccDbStructureStyle", module: "AeccNetwork130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_NETWORK_PART_CATALOG_DEF_NODE", cpp: "AeccDbNetworkCatalogDef", module: "AeccNetwork130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_NETWORK_PART_LIST", cpp: "AeccDbPartList", module: "AeccNetwork130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_NETWORK_PART_FAMILY_ITEM", cpp: "AeccDbPartFamilyItem", module: "AeccNetwork130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PART_SIZE_FILTER", cpp: "AeccDbPartSizeFilter", module: "AeccNetwork130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PRESSUREPIPES_NETWORK", cpp: "AeccDbPressurePipeNetwork", module: "AeccPressurePipes130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PRESSUREPIPE", cpp: "AeccDbPressurePipe", module: "AeccPressurePipes130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_FITTING", cpp: "AeccDbFitting", module: "AeccPressurePipes130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_APPURTENANCE", cpp: "AeccDbAppurtenance", module: "AeccPressurePipes130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PRESSURE_PART_LIST", cpp: "AeccDbPressurePartList", module: "AeccPressurePipes130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PRESSURE_PIPE_STYLE", cpp: "AeccDbPressurePipeStyle", module: "AeccPressurePipes130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_FITTING_STYLE", cpp: "AeccDbFittingStyle", module: "AeccPressurePipes130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_APPURTENANCE_STYLE", cpp: "AeccDbAppurtenanceStyle", module: "AeccPressurePipes130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILE", cpp: "AeccDbVAlignment", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_NOTIFICATIONINFOS", cpp: "AeccDbVAlignNotificationInfos", module: "AeccLand130", proxy_flags: 0x77c, entity: false },
    Class { dxf: "AECC_ENTITYEXTENDPARAM", cpp: "AeccDbVAlignFreeParabolaPassPtInfos", module: "AeccLand130", proxy_flags: 0x77c, entity: false },
    Class { dxf: "AECC_ENTITYCIRCLEINFOS", cpp: "AeccDbVAlignFreeCircleInfos", module: "AeccLand130", proxy_flags: 0x77c, entity: false },
    Class { dxf: "AECC_DB_FIXED_PARABOLA_HLPT", cpp: "AeccDbVAlignFixedParabolaHLPtInfos", module: "AeccLand130", proxy_flags: 0x77c, entity: false },
    Class { dxf: "AECC_DB_FIXED_PARABOLA_HLPTPATSPEAK", cpp: "AeccDbVAlignFixedParabolaHLPtPatsPeakInfos", module: "AeccLand130", proxy_flags: 0x77c, entity: false },
    Class { dxf: "AECC_DB_FIXED_ARC_HLPT", cpp: "AeccDbVAlignFixedArcHLPtInfos", module: "AeccLand130", proxy_flags: 0x77c, entity: false },
    Class { dxf: "AECC_DB_FLOAT_TANGENT_GRADELEN", cpp: "AeccDbVAlignFloatTangentGradeLenInfos", module: "AeccLand130", proxy_flags: 0x77c, entity: false },
    Class { dxf: "AECC_PROFILE_VIEW_STYLE", cpp: "AeccDbGraphStyleProfile", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILE_VIEW", cpp: "AeccDbGraphProfile", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_VALIGNMENT_LINE_LABEL_GROUP", cpp: "AeccDbVAlignmentLineLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_VALIGNMENT_PVI_LABEL_GROUP", cpp: "AeccDbVAlignmentPVILabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP", cpp: "AeccDbVAlignmentSagCurveLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP", cpp: "AeccDbVAlignmentCrestCurveLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_VALIGNMENT_STATION_LABEL_GROUP", cpp: "AeccDbVAlignmentStationLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP", cpp: "AeccDbVAlignmentMinorStationLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP", cpp: "AeccDbVAlignmentHAGeomPointLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT_STATION_LABEL_GROUP", cpp: "AeccDbAlignmentStationLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT_MINOR_STATION_LABEL_GROUP", cpp: "AeccDbAlignmentMinorStationLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT_GEOMPOINT_LABEL_GROUP", cpp: "AeccDbAlignmentGeomPointLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT_TANGENT_LABEL", cpp: "AeccDbAlignmentTangentLabel", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT_CURVE_LABEL", cpp: "AeccDbAlignmentCurveLabel", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT_SPIRAL_LABEL", cpp: "AeccDbAlignmentSpiralLabel", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT_PI_LABEL", cpp: "AeccDbAlignmentPILabel", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ALIGNMENT_INDEXED_PI_LABEL", cpp: "AeccDbAlignmentIndexedPILabel", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_STATION_OFFSET_LABEL", cpp: "AeccDbStaOffsetLabel", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ASSEMBLY", cpp: "AeccDbAssembly", module: "AeccRoadway130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SUBASSEMBLY", cpp: "AeccDbSubassembly", module: "AeccRoadway130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SUBASSEMBLY_STYLE", cpp: "AeccDbSubAssemblyStyle", module: "AeccRoadway130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSEMBLY_STYLE", cpp: "AeccDbAssemblyStyle", module: "AeccRoadway130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ROADWAY_STYLE_SET", cpp: "AeccDbRoadwayStyleSet", module: "AeccRoadway130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ROADWAYLINK_STYLE", cpp: "AeccDbRoadwayLinkStyle", module: "AeccRoadway130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ROADWAYSHAPE_STYLE", cpp: "AeccDbRoadwayShapeStyle", module: "AeccRoadway130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_CORRIDOR_STYLE", cpp: "AeccDbCorridorStyle", module: "AeccRoadway130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_NAME_TEMPLATES_ROOT", cpp: "AeccDbNameTemplatesRoot", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_NAME_TEMPLATES_NODE", cpp: "AeccDbNameTemplatesNode", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_CORRIDOR", cpp: "AeccDbCorridor", module: "AeccRoadway130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SAMPLE_LINE_STYLE", cpp: "AeccDbSampleLineStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_SAMPLE_LINE_GROUP", cpp: "AeccDbSampleLineGroup", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SAMPLE_LINE", cpp: "AeccDbSampleLine", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTION", cpp: "AeccDbSection", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_GRAPH_SECTION_VIEW", cpp: "AeccDbGraphCrossSection", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_OFFSET_ELEVATION_LABEL", cpp: "AeccDbOffsetElevLabel", module: "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTION_VIEW_DEPTH_LABEL", cpp: "AeccDbSectionViewDepthLabel", module: "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_INTERSECTION", cpp: "AeccDbIntersection", module: "AeccRoadway130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTION_STYLE", cpp: "AeccDbSectionStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_SAMPLE_LINE_GROUP_STYLE", cpp: "AeccDbSampleLineGroupStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_MASSHAULLINE", cpp: "AeccDbMassHaulLine", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_MASS_HAUL_LINE_STYLE", cpp: "AeccDbMassHaulLineStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_SECTION_VIEW_STYLE", cpp: "AeccDbGraphStyleCrossSection", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_SECTION_VIEW_BAND_STYLE_SET", cpp: "AeccDbGraphSectionBandStyleSet", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_SECTIONDATABAND_LABELGROUP", cpp: "AeccDbSectionDataBandLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTION_GRADEBREAK_LABEL_GROUP", cpp: "AeccDbSectionGradeBreakLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTION_OFFSET_LABEL_GROUP", cpp: "AeccDbSectionOffsetLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP", cpp: "AeccDbSectionMinorOffsetLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTION_SEGMENT_LABEL_GROUP", cpp: "AeccDbSectionSegmentLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP", cpp: "AeccDbSectionCorridorPointLabeling", module: "AeccRoadway130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_INTERSECTION_STYLE", cpp: "AeccDbIntersectionStyle", module: "AeccRoadway130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ROADWAYMARKER_STYLE", cpp: "AeccDbRoadwayMarkerStyle", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_NODE", cpp: "AeccDbLabelNode", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_COLLECTOR_STYLE", cpp: "AeccDbLabelStyleCollector", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_TEXT_STYLE", cpp: "AeccDbLabelStyleText", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_TEXT_ITERATOR_STYLE", cpp: "AeccDbLabelStyleTextIterator", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_RADIAL_LINE_STYLE", cpp: "AeccDbLabelStyleRadialLine", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_BLOCK_STYLE", cpp: "AeccDbLabelStyleBlock", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_TICK_STYLE", cpp: "AeccDbLabelStyleTick", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_VECTOR_ARROW_STYLE", cpp: "AeccDbLabelStyleVectorArrow", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_LABEL_TEXT_ITERATOR_CURVE_OR_SPIRAL_STYLE", cpp: "AeccDbLabelStyleTextIteratorCurveOrSpiral", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILE_VIEW_DATA_BAND_STYLE", cpp: "AeccDbGraphStyleProfileDataBands", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILE_VIEW_VERTICAL_GEOMETRY_BAND_STYLE", cpp: "AeccDbGraphStyleVertGeometryBands", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILE_VIEW_HORIZONTAL_GEOMETRY_BAND_STYLE", cpp: "AeccDbGraphStyleHorGeometryBands", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILEDATABAND_LABELGROUP", cpp: "AeccDbProfileDataBandLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_VERTICALGEOMETRYBAND_LABELGROUP", cpp: "AeccDbVerticalGeometryBandLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_HORIZONTALGEOMETRYBAND_LABELGROUP", cpp: "AeccDbHorizontalGeometryBandLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PROFILE_VIEW_SUPERELEVATION_DIAGRAM_BAND_STYLE", cpp: "AeccDbGraphStyleSuperElevationBands", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILE_VIEW_SECTIONAL_DATA_BAND_STYLE", cpp: "AeccDbGraphStyleSectionalDataBands", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_PROFILE_VIEW_PIPE_NETWORK_BAND_STYLE", cpp: "AeccDbGraphProfileStylePipeNetworkBand", module: "AeccNetwork130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_SUPERELEVATIONBAND_LABELGROUP", cpp: "AeccDbSuperElevationBandLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_SECTIONALDTABAND_LABELGROUP", cpp: "AeccDbSectionalDataBandLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_GRAPH_PROFILE_NETWORK_PART", cpp: "AeccDbGraphProfileNetworkPart", module: "AeccNetwork130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PIPENETWORKBAND_LABELGROUP", cpp: "AeccDbPipeNetworkBandLabeling", module: "AeccLand130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_PROFILE_LABEL_SET", cpp: "AeccDbVAlignStnLabelsDlgTemplate", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSOC_ACTION", cpp: "AeccDbAssocAction", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSOC_OFFSET_VALIGNMENT_ACTION_BODY", cpp: "AeccDbAssocOffsetVAlignment", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSOC_OFFSET_ALIGNMENT_ACTION_BODY", cpp: "AeccDbAssocOffsetAlignment", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSOC_PVILOCKING_MULTIALIGNINTER_ACTION_BODY", cpp: "AeccDbAssocPviLockingMultiAlignInter", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSOC_INTERSECTION_ACTION_BODY", cpp: "AeccDbAssocIntersection", module: "AeccRoadway130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSOC_CURBRETURN_ALIGNMENT_ACTION_BODY", cpp: "AeccDbAssocCurbReturnAlignment", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSOC_CURBRETURN_VALIGNMENT_ACTION_BODY", cpp: "AeccDbAssocCurbReturnVAlignment", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_INTERSECTION_LOCATION_LABEL", cpp: "AeccDbIntersectionLocationLabel", module: "AeccRoadway130", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_ASSOC_DEPENDENCY", cpp: "AeccDbAssocDependency", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_ASSOC_DEPENDENCY_BODY", cpp: "AeccDbAssocDependencyBody", module: "AeccvBase130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_COGO_POINT", cpp: "AeccDbCogoPoint", module: "AeccLand130", proxy_flags: 0x33c, entity: true },
    Class { dxf: "AECC_POND", cpp: "AeccDbPond", module: "AeccStormWaterControl130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_UNDERGROUNDSTORAGE", cpp: "AeccDbUndergroundStorage", module: "AeccStormWaterControl130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_CHANNEL", cpp: "AeccDbChannel", module: "AeccDrainageChannel130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_GRADING_GROUP", cpp: "AeccDbGradingGroup", module: "AeccLand130", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_GRADING_CRITERIA_SET", cpp: "AeccDbGradingCriteriaSet", module: "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x81, entity: false },
    Class { dxf: "AECC_GRADING", cpp: "AeccDbGrading", module: "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    // The stormwater model context's classes, recorded from the application's
    // own class table (see the context readers in `stormwater.rs`).
    Class { dxf: "AECC_COMPONENT", cpp: "AeccDbComponent", module: "AECCDRAINAGEDESIGNBASE130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x400, entity: false },
    Class { dxf: "AECC_ENTITY_COMPONENT_VERSIONS", cpp: "AeccDbEntityComponentVersions", module: "AECCDRAINAGEDESIGNBASE130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x400, entity: false },
    Class { dxf: "AECC_SCHEMA_BASED_OBJECT", cpp: "AeccDbSchemaBasedObject", module: "AECCDRAINAGEDESIGNBASE130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x400, entity: false },
    Class { dxf: "AECC_DRAINAGE_CONNECTOR", cpp: "AeccDbDrainageConnector", module: "AeccvBase130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x400, entity: false },
    // The pond style family, recorded from the application's own class
    // table (the style's maintenance version is 26 as well — see
    // `class_maintenance`).
    Class { dxf: "AECC_POND_STYLE", cpp: "AeccDbPondStyle", module: "AeccStormWaterControl130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x400, entity: false },
    Class { dxf: "AECC_DISP_REP_POND", cpp: "AeccDbDispRepPond", module: "AeccStormWaterControl130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x0, entity: false },
    // The catchment family, recorded from the application's own class
    // table (the user-added catchment round; all three entity classes).
    Class { dxf: "AECC_CATCHMENT", cpp: "AeccDbCatchmentArea", module: "AeccHydrology130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_STR_CATCHMENT_AREA_GROUP", cpp: "AeccDbCatchmentAreaGroup", module: "AeccHydrology130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: false },
    Class { dxf: "AECC_STR_CATCHMENT_AREA_GROUPS", cpp: "AeccDbCatchmentAreaGroups", module: "AeccHydrology130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: false },
    Class { dxf: "AECC_CATCHMENTAREA_LABEL", cpp: "AeccDbCatchmentAreaLabel", module: "AeccHydrology130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
    Class { dxf: "AECC_FLOWPATH_LABEL", cpp: "AeccDbFlowSegmentLabel", module: "AeccHydrology130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com", proxy_flags: 0x37d, entity: true },
];

/// The class entry's DWG schema version: the stormwater control classes
/// (pond, underground storage, channel) are recorded with 26 in the
/// reference application's class table; every other written class keeps
/// the established 25 the application accepts.
fn class_dwg_version(dxf: &str) -> i32 {
    if matches!(
        dxf,
        "AECC_POND"
            | "AECC_UNDERGROUNDSTORAGE"
            | "AECC_CHANNEL"
            | "AECC_COMPONENT"
            | "AECC_ENTITY_COMPONENT_VERSIONS"
            | "AECC_SCHEMA_BASED_OBJECT"
            | "AECC_DRAINAGE_CONNECTOR"
            | "AECC_POND_STYLE"
            | "AECC_DISP_REP_POND"
    ) {
        26
    } else {
        25
    }
}

/// The class entry's DWG maintenance release: the pond style family is
/// recorded with 26 (like its schema version), every other written class
/// with 0.
fn class_maintenance(dxf: &str) -> i32 {
    if matches!(dxf, "AECC_POND_STYLE" | "AECC_DISP_REP_POND") {
        26
    } else {
        0
    }
}

pub(super) fn invalid(message: &str) -> DxfError {
    DxfError::Parse(message.into())
}

/// Registers `dxf` (once) and returns its DWG type code.
pub(super) fn register(doc: &mut CadDocument, dxf: &str) -> Result<i16, DxfError> {
    if let Some(class) = doc.classes.get_by_name(dxf) {
        return Ok(class.class_number);
    }
    let class = CLASSES.iter().find(|c| c.dxf == dxf).ok_or_else(|| invalid("unknown civil class"))?;
    let mut entry = if class.entity { DxfClass::new_entity(class.dxf, class.cpp) } else { DxfClass::new(class.dxf, class.cpp) };
    entry.application_name = class.module.into();
    entry.proxy_flags = ProxyFlags(class.proxy_flags);
    entry.dwg_version = class_dwg_version(dxf);
    entry.maintenance_version = class_maintenance(dxf);
    doc.classes.add_or_update(entry);
    doc.classes.get_by_name(dxf).map(|c| c.class_number).ok_or_else(|| invalid("civil class was not registered"))
}

/// One reference of a record body and its kind.
#[derive(Clone, Copy)]
pub(super) struct Ref(pub DwgReferenceType, pub u64);

pub(super) fn soft_pointer(h: u64) -> Ref {
    Ref(DwgReferenceType::SoftPointer, h)
}
pub(super) fn hard_pointer(h: u64) -> Ref {
    Ref(DwgReferenceType::HardPointer, h)
}
pub(super) fn soft_owner(h: u64) -> Ref {
    Ref(DwgReferenceType::SoftOwnership, h)
}

/// A record body: fields go to `w`, references and texts are listed here
/// and written after the fields, in order.
pub(super) struct Body {
    pub refs: Vec<Ref>,
    pub strings: Vec<String>,
}

/// Writes the constant bit run `bits` ("0"/"1" characters).
pub(super) fn bits(w: &mut DwgMergedWriter, bits: &str) {
    for b in bits.bytes() {
        w.write_bit(b == b'1');
    }
}

/// BL in its one-byte form even for 0 (some fields are always written so).
pub(super) fn bl_byte(w: &mut DwgMergedWriter, value: u8) {
    w.write_2bits(1);
    w.write_byte(value);
}

fn finish(w: &mut DwgMergedWriter, body: &Body) {
    for r in &body.refs {
        w.write_handle(r.0, r.1);
    }
    for s in &body.strings {
        w.write_variable_text(s);
    }
}

/// Encodes and stores (or replaces) a civil dictionary object.
pub(super) fn put_object(
    doc: &mut CadDocument,
    dxf: &str,
    handle: Handle,
    owner: Handle,
    reactors: Vec<Handle>,
    fields: impl FnOnce(&mut DwgMergedWriter),
    body: Body,
) -> Result<(), DxfError> {
    put_record(doc, dxf, handle, owner, reactors, true, fields, body)
}

/// [`put_object`] for a record that does not open with the version word
/// (part definitions).
pub(super) fn put_plain_object(
    doc: &mut CadDocument,
    dxf: &str,
    handle: Handle,
    owner: Handle,
    reactors: Vec<Handle>,
    fields: impl FnOnce(&mut DwgMergedWriter),
    body: Body,
) -> Result<(), DxfError> {
    put_record(doc, dxf, handle, owner, reactors, false, fields, body)
}

#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn put_record(
    doc: &mut CadDocument,
    dxf: &str,
    handle: Handle,
    owner: Handle,
    reactors: Vec<Handle>,
    versioned: bool,
    fields: impl FnOnce(&mut DwgMergedWriter),
    body: Body,
) -> Result<(), DxfError> {
    let type_code = register(doc, dxf)?;
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw, handle_bits) = writer.encode_civil_object(type_code, handle, owner, &reactors, |w| {
        if versioned {
            w.write_bit_short(VERSION);
        }
        fields(w);
        finish(w, &body);
    });
    let mut object = ToolsetObject::new(dxf, handle, owner);
    object.cpp_class_name = CLASSES.iter().find(|c| c.dxf == dxf).map(|c| c.cpp).unwrap_or("").into();
    object.reactors = reactors;
    object.raw_dwg_data = Some(raw);
    object.raw_dwg_handle_bits = handle_bits;
    object.raw_dwg_version = Some(doc.version);
    doc.objects.insert(handle, ObjectType::Civil(object));
    Ok(())
}

/// Re-encodes the civil object at `handle` with new fields, keeping its
/// class, owner, reactors and extension dictionary.
pub(super) fn rewrite_object(doc: &mut CadDocument, handle: Handle, fields: impl FnOnce(&mut DwgMergedWriter), body: Body) -> Result<(), DxfError> {
    let old = object(doc, handle).ok_or_else(|| invalid("no civil object to rewrite"))?.clone();
    let type_code = register(doc, &old.dxf_name)?;
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw, handle_bits) = writer.encode_civil_object_with(type_code, handle, old.owner, &old.reactors, &old.xdictionary_handle, |w| {
        w.write_bit_short(VERSION);
        fields(w);
        finish(w, &body);
    });
    let mut object = old;
    object.raw_dwg_data = Some(raw);
    object.raw_dwg_handle_bits = handle_bits;
    object.raw_dwg_version = Some(doc.version);
    doc.objects.insert(handle, ObjectType::Civil(object));
    Ok(())
}

/// [`rewrite_object`] for records whose references stay the same: the
/// record's handle-stream tail (owner, reactors, extension dictionary,
/// class-body references) is carried over from the old record verbatim
/// instead of being re-encoded.
///
/// Why: the reference application writes some records' references in a
/// shorter relative form (a criterion-set record carries a 2-byte
/// reference where re-encoding produces 3 bytes) while other records
/// (the criteria themselves) carry exactly the re-encoded absolute
/// form. The captures do not show the rule behind the choice, so the
/// shared encoder is left untouched and records this lane rewrites
/// keep the reference bytes the application wrote. The new handle
/// stream is byte-aligned, so the splice replaces whole tail bits; the
/// carried tail ends in the application's own 1-filled final byte.
pub(super) fn rewrite_object_keeping_handle_tail(
    doc: &mut CadDocument,
    handle: Handle,
    fields: impl FnOnce(&mut DwgMergedWriter),
    body: Body,
) -> Result<(), DxfError> {
    let old = object(doc, handle).ok_or_else(|| invalid("no civil object to rewrite"))?.clone();
    // The owner chunk's form in the record's own bytes: the rewrite
    // re-encodes the record when its references change, and the owner
    // chunk is part of the bytes the captures prove (the grading stages
    // carry a relative owner chunk where the crate's default re-encode
    // writes an absolute one). Unreadable bytes keep the crate's
    // present choice.
    let owner_form = old.raw_dwg_data.as_deref().and_then(|raw| {
        let objects = crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader::new(
            Vec::new(),
            doc.version,
            Default::default(),
        )
        .ok()?;
        let (_, mut reader) = objects.read_raw_record(raw, old.raw_dwg_handle_bits).ok()?;
        let (_, form) = objects.read_common_non_entity_data_formed(&mut reader, 0);
        reader.check_error().ok()?;
        Some(form)
    }).flatten();
    let carried = match (&old.raw_dwg_data, old.raw_dwg_handle_bits) {
        (Some(raw), bits) if bits > 0 => Some((raw.clone(), bits)),
        _ => None,
    };
    // The tail is only faithful when the reference values it carries are
    // the references the body wants; otherwise fall back to re-encoding.
    let refs_unchanged = carried.as_ref().is_some_and(|_| {
        let kind = |r: &Ref| r.0.code();
        refs_of(&old).is_some_and(|r| {
            r.len() == body.refs.len()
                && r.iter().zip(&body.refs).all(|(a, b)| kind(a) == kind(b) && a.1 == b.1)
        })
    });
    let type_code = register(doc, &old.dxf_name)?;
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw, handle_bits) = writer.encode_civil_object_with_owner_form(type_code, handle, old.owner, &old.reactors, &old.xdictionary_handle, owner_form, |w| {
        w.write_bit_short(VERSION);
        fields(w);
        finish(w, &body);
    });
    if let (Some((old_raw, old_bits)), true) = (carried, refs_unchanged) {
        let prefix_bits = raw.len() as i64 * 8 - handle_bits;
        let old_total_bits = old_raw.len() as i64 * 8;
        if prefix_bits > 0 && old_total_bits >= old_bits {
            // Bit-precise splice: the new record's data prefix, then the
            // old record's handle-stream tail verbatim (which ends in the
            // application's own 1-filled final byte).
            let total_bits = prefix_bits + old_bits;
            let get = |buf: &[u8], i: i64| (buf[(i / 8) as usize] >> (7 - i % 8)) & 1;
            let mut out = vec![0u8; ((total_bits + 7) / 8) as usize];
            for i in 0..total_bits {
                let bit = if i < prefix_bits {
                    get(&raw, i)
                } else {
                    get(&old_raw, old_total_bits - old_bits + (i - prefix_bits))
                };
                out[(i / 8) as usize] |= bit << (7 - i % 8);
            }
            let mut object = old;
            object.raw_dwg_data = Some(out);
            object.raw_dwg_handle_bits = old_bits;
            object.raw_dwg_version = Some(doc.version);
            doc.objects.insert(handle, ObjectType::Civil(object));
            return Ok(());
        }
    }
    let mut object = old;
    object.raw_dwg_data = Some(raw);
    object.raw_dwg_handle_bits = handle_bits;
    object.raw_dwg_version = Some(doc.version);
    doc.objects.insert(handle, ObjectType::Civil(object));
    Ok(())
}

/// The references of a civil object as written: kind and handle, in
/// stream order.
pub(super) fn refs_of(object: &ToolsetObject) -> Option<Vec<Ref>> {
    object
        .typed_handles()
        .into_iter()
        .map(|(h, kind)| {
            let kind = match kind {
                2 => DwgReferenceType::SoftOwnership,
                3 => DwgReferenceType::HardOwnership,
                4 => DwgReferenceType::SoftPointer,
                5 => DwgReferenceType::HardPointer,
                _ => return None,
            };
            Some(Ref(kind, h))
        })
        .collect()
}

/// Encodes a civil entity and stores it (replacing one with the same handle).
pub(super) fn put_entity(
    doc: &mut CadDocument,
    dxf: &str,
    common: EntityCommon,
    fields: impl FnOnce(&mut DwgMergedWriter),
    body: Body,
) -> Result<Handle, DxfError> {
    let type_code = register(doc, dxf)?;
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw, handle_bits) = writer.encode_aec_entity(type_code, &common, |w| {
        fields(w);
        finish(w, &body);
    });
    let cpp = CLASSES.iter().find(|c| c.dxf == dxf).map(|c| c.cpp).unwrap_or("");
    let mut data = ToolsetEntity::from_parts(dxf, cpp, common.graphic_data.as_deref());
    data.dwg_type_code = type_code;
    data.dwg_handle_bits = handle_bits;
    data.dwg_source_version = Some(doc.version);
    data.raw_dwg_data = Some(raw);
    let handle = common.handle;
    let entity = EntityType::Extended(Box::new(ExtendedEntity { common, data: ExtendedEntityData::Civil(data) }));
    if let Some(slot) = doc.get_entity_mut(handle) {
        *slot = entity;
        return Ok(handle);
    }
    doc.add_entity(entity).map_err(|e| invalid(&format!("civil entity was not added: {e}")))
}

/// New civil entities of one class (`commons` with new handles), as
/// [`put_entity`] for each, `fields` writing the i-th one's fields. One
/// writer encodes them all, so many entities do not scan the drawing once
/// each.
pub(super) fn put_new_entities(
    doc: &mut CadDocument,
    dxf: &str,
    commons: Vec<EntityCommon>,
    fields: impl Fn(usize, &mut DwgMergedWriter),
    body: &Body,
) -> Result<Vec<Handle>, DxfError> {
    let type_code = register(doc, dxf)?;
    let cpp = CLASSES.iter().find(|c| c.dxf == dxf).map(|c| c.cpp).unwrap_or("");
    let mut writer = DwgObjectWriter::new(doc)?;
    let entities: Vec<EntityType> = commons
        .into_iter()
        .enumerate()
        .map(|(i, common)| {
            let (raw, handle_bits) = writer.encode_aec_entity(type_code, &common, |w| {
                fields(i, w);
                finish(w, body);
            });
            let mut data = ToolsetEntity::from_parts(dxf, cpp, common.graphic_data.as_deref());
            data.dwg_type_code = type_code;
            data.dwg_handle_bits = handle_bits;
            data.dwg_source_version = Some(doc.version);
            data.raw_dwg_data = Some(raw);
            EntityType::Extended(Box::new(ExtendedEntity { common, data: ExtendedEntityData::Civil(data) }))
        })
        .collect();
    drop(writer);
    entities
        .into_iter()
        .map(|entity| doc.add_entity(entity).map_err(|e| invalid(&format!("civil entity was not added: {e}"))))
        .collect()
}

/// The civil object at `handle`.
pub(super) fn object(doc: &CadDocument, handle: Handle) -> Option<&ToolsetObject> {
    match doc.objects.get(&handle) {
        Some(ObjectType::Civil(a)) => Some(a),
        _ => None,
    }
}

/// Main stream (data, first body bit after the version word, end) of a
/// civil object.
pub(super) fn fields_of(object: &ToolsetObject) -> Option<(&[u8], usize, usize)> {
    let (data, start, end) = object.main_stream()?;
    let mut b = Bits::new(data, start, end);
    (b.bit_short()? == VERSION).then_some(())?;
    Some((data, b.pos, end))
}

/// The root tree node, `None` when the drawing has none.
pub(super) fn root(doc: &CadDocument) -> Option<Handle> {
    doc.named_objects_dictionary()?.get(ROOT)
}

/// Keys and nodes of the root tree node, in stored order.
pub(super) fn root_entries(doc: &CadDocument) -> Option<Vec<(i32, Handle)>> {
    let node = object(doc, root(doc)?)?;
    let (data, start, end) = fields_of(node)?;
    let mut b = Bits::new(data, start, end);
    (b.bit_long()? == 1).then_some(())?;
    let n = usize::try_from(b.bit_long()?).ok()?;
    let keys = (0..n).map(|_| b.bit_long()).collect::<Option<Vec<_>>>()?;
    let handles = node.decode().handles;
    (handles.len() >= n).then_some(())?;
    Some(keys.into_iter().zip(handles).map(|(k, h)| (k, Handle::new(h))).collect())
}

/// Node the root tree node keeps under `key`.
pub(super) fn root_node(doc: &CadDocument, key: i32) -> Option<Handle> {
    root_entries(doc)?.into_iter().find(|(k, _)| *k == key).map(|(_, h)| h)
}

fn write_root(doc: &mut CadDocument, handle: Handle, entries: &[(i32, Handle)], strings: Vec<String>) -> Result<(), DxfError> {
    let nod = doc.header.named_objects_dict_handle;
    let keys: Vec<i32> = entries.iter().map(|e| e.0).collect();
    put_object(
        doc,
        "AECC_TREE_NODE",
        handle,
        nod,
        vec![nod],
        |w| {
            w.write_bit_long(1);
            w.write_bit_long(keys.len() as i32);
            for k in &keys {
                w.write_bit_long(*k);
            }
            w.write_bit_long(0);
            bits(w, "010");
        },
        Body { refs: entries.iter().map(|e| soft_owner(e.1.value())).collect(), strings },
    )
}

/// Adds (or repoints) the root entry `key`.
pub(super) fn set_root_entry(doc: &mut CadDocument, key: i32, node: Handle) -> Result<(), DxfError> {
    let root = ensure_civil(doc)?;
    let mut entries = root_entries(doc).ok_or_else(|| invalid("root tree node cannot be read"))?;
    match entries.iter_mut().find(|e| e.0 == key) {
        Some(e) => e.1 = node,
        // The application stores the entries by hash bucket (key mod 8),
        // a new key last in its bucket (WP00 -> WP01 adds 32, 34, 75 so).
        None => {
            let bucket = |k: i32| k as u32 % 8;
            let at = entries.iter().position(|e| bucket(e.0) > bucket(key)).unwrap_or(entries.len());
            entries.insert(at, (key, node));
        }
    }
    let strings = object(doc, root).map(|o| o.decode().strings).unwrap_or_default();
    write_root(doc, root, &entries, strings)
}

/// Makes the drawing a civil drawing: adds the root tree node (and its
/// class) when the drawing has none. Returns the root.
///
/// The reference application builds its settings and style tree itself
/// when it opens a drawing whose root lacks them (docs/civil-write.md), so
/// nothing else is written here.
///
/// A tree kept as proxy objects, as in a DXF, becomes civil objects again.
///
/// # Errors
/// Returns an error for a drawing before DWG 2007, whose records keep their
/// texts another way, for a tree stored in the form of another version or
/// written by another release of the application, and for a `Root` entry that
/// is no civil tree.
pub fn ensure_civil(doc: &mut CadDocument) -> Result<Handle, DxfError> {
    if doc.version < DxfVersion::AC1021 {
        return Err(invalid("civil objects need DWG 2007 or later; save the drawing as DWG 2018 and try again"));
    }
    if let Some(root) = root(doc) {
        match doc.objects.get(&root) {
            // Another release of the application writes another version word,
            // and its records are laid out for that one.
            Some(ObjectType::Civil(tree)) if tree.main_stream().is_some() && fields_of(tree).is_none() => {
                return Err(invalid("the civil objects of the drawing were written by another release of their application; new ones cannot be added to them"));
            }
            Some(ObjectType::Civil(_)) => return Ok(root),
            Some(ObjectType::ProxyObject(_)) => {
                revive_proxies(doc)?;
                return Ok(root);
            }
            Some(_) => return Err(invalid("the entry Root of the drawing is no civil tree")),
            // The entry outlived its record: the tree is made again.
            None => {}
        }
    }
    let handle = doc.allocate_handle();
    write_root(doc, handle, &[], ROOT_STRINGS.iter().map(|s| s.to_string()).collect())?;
    doc.named_objects_dictionary_mut().ok_or_else(|| invalid("drawing has no named objects dictionary"))?.insert(ROOT, handle);
    Ok(handle)
}

/// Turns the proxy objects of civil classes into civil objects.
///
/// Only a proxy whose data is in the form of the drawing's own version is a
/// record of its class here; a DWG save writes it as that class for the same
/// reason. When one is in another form nothing is changed.
fn revive_proxies(doc: &mut CadDocument) -> Result<(), DxfError> {
    let filed = i32::from(dwg_internal_version(doc.version));
    let mut found = Vec::new();
    for (handle, object) in crate::document::in_key_order(&doc.objects) {
        let ObjectType::ProxyObject(proxy) = object else { continue };
        let class = doc.classes.iter().find(|class| i32::from(class.class_number) == proxy.class_id);
        let Some(class) = class.filter(|c| toolset_of(&c.dxf_name, &c.cpp_class_name, &c.application_name) == Some(Toolset::Civil)) else {
            continue;
        };
        if proxy.dwg_version != filed {
            let form = match proxy.dwg_version {
                27 => "2007",
                29 => "2010",
                31 => "2013",
                33 => "2018",
                _ => return Err(invalid("the civil objects of the drawing are proxies of an unknown version")),
            };
            return Err(invalid(&format!("the drawing keeps its civil objects in the form of DWG {form}; save it as DWG {form}, open that file and try again")));
        }
        if proxy.from_dxf || !proxy.dxf_data.is_empty() {
            return Err(invalid("the civil objects of the drawing are proxies in DXF form"));
        }
        let mut civil = ToolsetObject::new(class.dxf_name.as_str(), *handle, proxy.owner);
        civil.cpp_class_name.clone_from(&class.cpp_class_name);
        civil.reactors.clone_from(&proxy.reactors);
        civil.xdictionary_handle = proxy.xdictionary_handle;
        found.push(civil);
    }
    let mut records = DwgWriter::encode_records(doc, found.iter().map(|civil| civil.handle))?;
    for mut civil in found {
        let record = records.remove(&civil.handle).ok_or_else(|| invalid("a civil proxy object cannot be read"))?;
        civil.raw_dwg_data = Some(record.data);
        civil.raw_dwg_handle_bits = record.handle_bits;
        civil.raw_dwg_version = Some(record.version);
        doc.objects.insert(civil.handle, ObjectType::Civil(civil));
    }
    Ok(())
}

/// A node's fields after its child keys, its references after its
/// children, and its texts after its children's names.
pub(super) struct NodeTail {
    pub key: i32,
    pub children: Vec<(i32, u64)>,
    /// `(text id, name)` of the children whose keys are text ids.
    pub names: Vec<String>,
    pub bits: String,
    pub refs: Vec<Ref>,
    pub own: Vec<String>,
    pub texts: Vec<String>,
}

/// Reads a node record (root, tree, class, settings or feature style
/// node): key, children and everything after them, kept as they are.
pub(super) fn read_node(doc: &CadDocument, node: Handle) -> Option<NodeTail> {
    let o = object(doc, node)?;
    let (data, start, end) = fields_of(o)?;
    let mut b = Bits::new(data, start, end);
    let key = b.bit_long()?;
    let n = usize::try_from(b.bit_long()?).ok()?;
    let keys = (0..n).map(|_| b.bit_long()).collect::<Option<Vec<_>>>()?;
    let bits: String = (b.pos..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect();
    let typed = o.typed_handles();
    (typed.len() >= n).then_some(())?;
    let kind = |k: u8| match k {
        2 => DwgReferenceType::SoftOwnership,
        3 => DwgReferenceType::HardOwnership,
        4 => DwgReferenceType::SoftPointer,
        _ => DwgReferenceType::HardPointer,
    };
    let text = |k: i32| k as u32 & 0x8000_0000 != 0;
    let strings = o.decode().strings;
    let own_len = if text(key) { 2 } else { 1 };
    let named = keys.iter().filter(|k| text(**k)).count();
    (strings.len() >= own_len + named).then_some(())?;
    Some(NodeTail {
        key,
        children: keys.into_iter().zip(typed.iter().map(|t| t.0)).collect(),
        names: strings[own_len..own_len + named].to_vec(),
        bits,
        refs: typed[n..].iter().map(|(v, k)| Ref(kind(*k), *v)).collect(),
        own: strings[..own_len].to_vec(),
        texts: strings[own_len + named..].to_vec(),
    })
}

/// Adds child `(key, record)` named `name` (when `key` is a text id) to
/// a node, keeping everything else the node holds. Children are stored by
/// hash bucket (key mod 8), a new one last in its bucket.
/// A node keeps its children as a linear hash table (measured on the
/// marker style collection: 57 and 58 children in 10 buckets, buckets 0
/// and 1 split by key mod 16 and listed after bucket 7 as buckets 8 and
/// 9): with `count` buckets and `n` the largest power of two (at least 8)
/// not above it, a key's bucket is its key mod 2n when that is below
/// `count`, else its key mod n.
fn node_bucket(key: u32, count: u32) -> u32 {
    let mut n = 8;
    while n * 2 <= count {
        n *= 2;
    }
    let h = key % (2 * n);
    if h < count { h } else { key % n }
}

/// The bucket count the children's order shows: the smallest under which
/// their buckets never go down (8 when none fits).
fn node_buckets(children: &[(i32, u64)]) -> u32 {
    (8..=(2 * children.len() as u32).max(8) + 16)
        .find(|&b| children.windows(2).all(|w| node_bucket(w[0].0 as u32, b) <= node_bucket(w[1].0 as u32, b)))
        .unwrap_or(8)
}

pub(super) fn add_node_child(doc: &mut CadDocument, node: Handle, key: i32, child: Handle, name: &str) -> Result<(), DxfError> {
    let mut n = read_node(doc, node).ok_or_else(|| invalid("node record cannot be read"))?;
    let o = object(doc, node).ok_or_else(|| invalid("node record cannot be read"))?;
    let (dxf, owner, reactors) = (o.dxf_name.clone(), o.owner, o.reactors.clone());
    let text = |k: i32| k as u32 & 0x8000_0000 != 0;
    // Pair each text-keyed child with its name to keep them together.
    let mut names = n.names.clone().into_iter();
    let mut list: Vec<(i32, u64, Option<String>)> = n.children.iter().map(|c| (c.0, c.1, text(c.0).then(|| names.next().unwrap_or_default()))).collect();
    let buckets = node_buckets(&n.children);
    let bucket = |k: i32| node_bucket(k as u32, buckets);
    let at = list.iter().position(|c| bucket(c.0) > bucket(key)).unwrap_or(list.len());
    list.insert(at, (key, child.value(), text(key).then(|| name.to_string())));
    n.children = list.iter().map(|c| (c.0, c.1)).collect();
    let mut refs: Vec<Ref> = list.iter().map(|c| soft_owner(c.1)).collect();
    refs.extend(n.refs);
    let mut strings = n.own;
    strings.extend(list.iter().filter_map(|c| c.2.clone()));
    strings.extend(n.texts);
    put_object(
        doc,
        &dxf,
        node,
        owner,
        reactors,
        |w| {
            w.write_bit_long(n.key);
            w.write_bit_long(n.children.len() as i32);
            for c in &n.children {
                w.write_bit_long(c.0);
            }
            bits(w, &n.bits);
        },
        Body { refs, strings },
    )
}

/// Takes child `child` out of a node, keeping everything else the node
/// holds (the other children keep their order, so their buckets stand).
pub(super) fn remove_node_child(doc: &mut CadDocument, node: Handle, child: Handle) -> Result<(), DxfError> {
    let mut n = read_node(doc, node).ok_or_else(|| invalid("node record cannot be read"))?;
    let o = object(doc, node).ok_or_else(|| invalid("node record cannot be read"))?;
    let (dxf, owner, reactors) = (o.dxf_name.clone(), o.owner, o.reactors.clone());
    let text = |k: i32| k as u32 & 0x8000_0000 != 0;
    let mut names = n.names.clone().into_iter();
    let list: Vec<(i32, u64, Option<String>)> = n.children.iter().map(|c| (c.0, c.1, text(c.0).then(|| names.next().unwrap_or_default()))).filter(|c| c.1 != child.value()).collect();
    n.children = list.iter().map(|c| (c.0, c.1)).collect();
    let mut refs: Vec<Ref> = list.iter().map(|c| soft_owner(c.1)).collect();
    refs.extend(n.refs);
    let mut strings = n.own;
    strings.extend(list.iter().filter_map(|c| c.2.clone()));
    strings.extend(n.texts);
    put_object(
        doc,
        &dxf,
        node,
        owner,
        reactors,
        |w| {
            w.write_bit_long(n.key);
            w.write_bit_long(n.children.len() as i32);
            for c in &n.children {
                w.write_bit_long(c.0);
            }
            bits(w, &n.bits);
        },
        Body { refs, strings },
    )
}

/// Renames child `child` of a node: the name the node keeps for it when
/// its key is a text id (a child keyed by a number is named by its own
/// record); everything else the node holds stays.
pub(super) fn rename_node_child(doc: &mut CadDocument, node: Handle, child: Handle, name: &str) -> Result<(), DxfError> {
    let mut n = read_node(doc, node).ok_or_else(|| invalid("node record cannot be read"))?;
    let o = object(doc, node).ok_or_else(|| invalid("node record cannot be read"))?;
    let (dxf, owner, reactors) = (o.dxf_name.clone(), o.owner, o.reactors.clone());
    let text = |k: i32| k as u32 & 0x8000_0000 != 0;
    let Some(at) = n.children.iter().filter(|c| text(c.0)).position(|c| c.1 == child.value()) else { return Ok(()) };
    n.names[at] = name.to_string();
    let mut refs: Vec<Ref> = n.children.iter().map(|c| soft_owner(c.1)).collect();
    refs.extend(n.refs);
    let mut strings = n.own;
    strings.extend(n.names);
    strings.extend(n.texts);
    put_object(
        doc,
        &dxf,
        node,
        owner,
        reactors,
        |w| {
            w.write_bit_long(n.key);
            w.write_bit_long(n.children.len() as i32);
            for c in &n.children {
                w.write_bit_long(c.0);
            }
            bits(w, &n.bits);
        },
        Body { refs, strings },
    )
}
