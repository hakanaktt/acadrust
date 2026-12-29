//! Graphical entity types.
//!
//! This module contains all 41 supported CAD entity types — from simple
//! primitives ([`Line`], [`Circle`], [`Arc`]) through complex objects
//! ([`Hatch`], [`Spline`], [`MultiLeader`], [`Mesh`]).
//!
//! Every entity carries [`EntityCommon`] data (layer, color, line weight,
//! handle, etc.) alongside its type-specific fields.
//!
//! Entities are stored in [`CadDocument`](crate::document::CadDocument) and
//! wrapped in the [`EntityType`] enum for heterogeneous collections.

use crate::types::{BoundingBox3D, Color, Handle, LineWeight, Transform, Transparency, Vector3};

pub mod acis;
pub mod arc;
pub mod attribute_definition;
pub mod attribute_entity;
pub mod block;
pub mod centerline;
pub mod circle;
pub mod dimension;
pub mod ellipse;
pub mod embedded_entity;
pub mod extended_entity;
pub mod face3d;
pub mod hatch;
pub mod helix;
pub mod insert;
pub mod leader;
pub mod light;
pub mod line;
pub mod lwpolyline;
pub mod mesh;
pub mod mline;
pub mod modification;
pub mod mtext;
pub mod mtext_format;
pub mod multileader;
pub mod ole2frame;
pub mod ole_presentation;
pub mod point;
pub mod polyface_mesh;
pub mod polygon_mesh;
pub mod polyline;
pub mod polyline3d;
pub mod proxy_graphics;
pub mod raster_image;
pub mod ray;
pub mod section_symbol;
pub mod seqend;
pub mod shape;
pub mod solid;
pub mod solid3d;
pub mod spline;
pub mod surface;
pub mod table;
pub mod text;
pub mod tolerance;
pub mod underlay;
pub mod online_map;
pub mod unknown_entity;
pub mod view_border;
pub mod viewport;
pub mod wipeout;
pub mod xline;

// Preserve existing module paths for callers of the modification tools.
pub use modification::mirror::MirrorOptions;
pub use modification::mirror3d::MirrorPlane;
pub use modification::rotate::RotationAxis;
pub use modification::{explode, mirror, mirror3d, rotate, rotate3d, transform, translate};

pub use arc::Arc;
pub use attribute_definition::{
    AttributeDefinition, AttributeFlags, HorizontalAlignment, MTextFlag, VerticalAlignment,
};
pub use attribute_entity::AttributeEntity;
pub use block::{Block, BlockEnd};
pub use centerline::{
    CenterLineAssociation, CenterLineSource, CenterLineSourceKind, CenterMarkAssociation,
    CenterMarkSource, CenterMarkSourceKind, CENTERLINE_XDATA_APPLICATION,
    CENTERMARK_XDATA_APPLICATION,
};
pub use circle::Circle;
pub use dimension::*;
pub use ellipse::Ellipse;
pub use embedded_entity::EmbeddedEntity;
pub use extended_entity::*;
pub use face3d::{Face3D, InvisibleEdgeFlags};
pub use hatch::*;
pub use helix::{Helix, HelixConstraint};
pub use insert::Insert;
pub use leader::{HooklineDirection, Leader, LeaderCreationType, LeaderPathType};
pub use light::{Light, LightPhotometricData};
pub use line::Line;
pub use lwpolyline::{LwPolyline, LwVertex};
pub use mesh::{Mesh, MeshBuilder, MeshEdge, MeshFace};
pub use mline::{
    MLine, MLineBuilder, MLineFlags, MLineJustification, MLineSegment, MLineStyle,
    MLineStyleElement, MLineStyleFlags, MLineVertex,
};
pub use mtext::{AttachmentPoint, DrawingDirection, MText, MTextColumnData};
pub use multileader::{
    BlockAttribute, BlockContentConnectionType, FlowDirectionType, LeaderContentType, LeaderLine,
    LeaderLinePropertyOverrideFlags, LeaderRoot, LineSpacingStyle, MultiLeader,
    MultiLeaderAnnotContext, MultiLeaderArrowheadOverride, MultiLeaderBuilder, MultiLeaderPathType,
    MultiLeaderPropertyOverrideFlags, StartEndPointPair, TextAlignmentType, TextAngleType,
    TextAttachmentDirectionType, TextAttachmentPointType, TextAttachmentType,
};
pub use ole2frame::{Ole2Frame, OleFrameEnvelope, OleObjectType};
pub use ole_presentation::{extract_presentation, ole_user_type, OlePresentation};
pub use point::Point;
pub use polyface_mesh::{
    PolyfaceFace, PolyfaceMesh, PolyfaceMeshFlags, PolyfaceSmoothType, PolyfaceVertex,
    PolyfaceVertexFlags,
};
pub use polygon_mesh::{
    PolygonMesh as PolygonMeshEntity, PolygonMeshFlags, PolygonMeshVertex, SurfaceSmoothType,
};
pub use polyline::{
    Polyline, Polyline2D, PolylineFlags, SmoothSurfaceType, Vertex2D, Vertex3D, VertexFlags,
};
pub use polyline3d::{Polyline3D, Polyline3DFlags, Vertex3DPolyline};
pub use proxy_graphics::{
    CheckedProxyGraphicRecord, CheckedProxyGraphics, ProxyGraphicCommand, ProxyGraphicError,
    ProxyGraphicErrorReason, ProxyGraphicRecord, ProxyGraphics, ProxyLegacyText,
    ProxyLegacyTextStyle, ProxyLwPolyline, ProxyStyledUnicodeText, ProxyUnicodeText,
    MAX_PROXY_GRAPHICS_BYTES, MAX_PROXY_GRAPHICS_RECORDS, MAX_PROXY_TRANSFORM_DEPTH,
};
pub use raster_image::{
    ClipBoundary, ClipMode, ClipType, ImageDefinition, ImageDisplayFlags, ImageDisplayQuality,
    ImageStoredClass, RasterImage, RasterImageBuilder, ResolutionUnit,
};
pub use ray::Ray;
pub use section_symbol::{SectionSymbol, SectionSymbolPoint, SectionViewStyle};
pub use seqend::Seqend;
pub use shape::{gdt_shapes, standard_shapes, Shape};
pub use solid::Solid;
pub use solid3d::{
    AcisData, AcisMaterial, AcisVersion, Body, Region, Silhouette, Solid3D, Wire, WireType,
};
pub use spline::{Spline, SplineFlags};
pub use surface::{Surface, SurfaceData, SurfaceKind, SurfaceRoundTrip, SurfaceSweepOptions};
pub use table::{
    BorderPropertyFlags, BorderType, BreakFlowDirection, BreakOptionFlags, CellBorder, CellContent,
    CellContentGeometry, CellEdgeFlags, CellRange, CellStateFlags, CellStyle,
    CellStylePropertyFlags, CellStyleType, CellType, CellValue, CellValueType, ContentLayoutFlags,
    LegacyBorderOverrides, LegacyTableStyleOverride, Table, TableAttribute, TableBreakData,
    TableBreakRange, TableBuilder, TableCell, TableCellContentType, TableColumn, TableCustomData,
    TableRow, ValueUnitType,
};
pub use text::{Text, TextHorizontalAlignment, TextVerticalAlignment};
pub use tolerance::{gdt_symbols, Tolerance};
pub use underlay::{
    DgnUnderlay, DgnUnderlayDefinition, DwfUnderlay, DwfUnderlayDefinition, PdfUnderlay,
    PdfUnderlayDefinition, Underlay, UnderlayDefinition, UnderlayDisplayFlags, UnderlayType,
};
pub use online_map::OnlineMap;
pub use unknown_entity::UnknownEntity;
pub use view_border::ViewBorder;
pub use viewport::{GridFlags, StandardView, Viewport, ViewportRenderMode, ViewportStatusFlags};
pub use wipeout::{Wipeout, WipeoutClipMode, WipeoutClipType, WipeoutDisplayFlags};
pub use xline::XLine;

/// Base trait for all CAD entities.
///
/// Common fields live on [`EntityCommon`]. Implement [`Self::common`] and
/// [`Self::common_mut`]; the handle, layer, color, line weight, transparency,
/// and visibility methods forward to those.
#[whichever::dispatchable]
pub trait Entity {
    /// Common entity fields.
    fn common(&self) -> &EntityCommon;

    /// Mutable common entity fields.
    fn common_mut(&mut self) -> &mut EntityCommon;

    /// Get the entity's unique handle
    fn handle(&self) -> Handle {
        self.common().handle
    }

    /// Set the entity's handle
    fn set_handle(&mut self, handle: Handle) {
        self.common_mut().handle = handle;
    }

    /// Get the entity's layer name
    fn layer(&self) -> &str {
        &self.common().layer
    }

    /// Set the entity's layer name
    fn set_layer(&mut self, layer: String) {
        self.common_mut().layer = layer;
    }

    /// Get the entity's color
    fn color(&self) -> Color {
        self.common().color
    }

    /// Set the entity's color
    fn set_color(&mut self, color: Color) {
        self.common_mut().color = color;
    }

    /// Get the entity's line weight
    fn line_weight(&self) -> LineWeight {
        self.common().line_weight
    }

    /// Set the entity's line weight
    fn set_line_weight(&mut self, weight: LineWeight) {
        self.common_mut().line_weight = weight;
    }

    /// Get the entity's transparency
    fn transparency(&self) -> Transparency {
        self.common().transparency
    }

    /// Set the entity's transparency
    fn set_transparency(&mut self, transparency: Transparency) {
        self.common_mut().transparency = transparency;
    }

    /// Check if the entity is invisible
    fn is_invisible(&self) -> bool {
        self.common().invisible
    }

    /// Set the entity's visibility
    fn set_invisible(&mut self, invisible: bool) {
        self.common_mut().invisible = invisible;
    }

    /// Get the bounding box of the entity
    fn bounding_box(&self) -> BoundingBox3D;

    /// Transform the entity by a translation vector
    fn translate(&mut self, offset: Vector3);

    /// Get the entity type name
    fn entity_type(&self) -> &'static str;

    /// Apply a general transform to the entity
    ///
    /// This is the main transformation method. Default implementation
    /// only supports translation for backward compatibility.
    fn apply_transform(&mut self, transform: &Transform) {
        // Default: extract translation and apply
        let origin = Vector3::ZERO;
        let translated = transform.apply(origin);
        self.translate(translated);
    }

    /// Apply rotation around an axis
    fn apply_rotation(&mut self, axis: Vector3, angle: f64) {
        self.apply_transform(&Transform::from_rotation(axis, angle));
    }

    /// Rotate around `center` in the world XY plane.
    fn rotate(&mut self, center: Vector3, angle: f64) {
        self.rotate_about_axis(center, Vector3::UNIT_Z, angle);
    }

    /// Rotate around the world-space line through `center` parallel to `axis`.
    fn rotate_about_axis(&mut self, center: Vector3, axis: Vector3, angle: f64) {
        if !center.x.is_finite()
            || !center.y.is_finite()
            || !center.z.is_finite()
            || !axis.x.is_finite()
            || !axis.y.is_finite()
            || !axis.z.is_finite()
            || !angle.is_finite()
            || axis.length_squared() <= f64::EPSILON
            || angle == 0.0
        {
            return;
        }
        self.apply_transform(&Transform::from_rotation_with_origin(axis, angle, center));
    }

    /// Rotate around the 3D line passing through `first` and `second`.
    fn rotate_about_line(&mut self, first: Vector3, second: Vector3, angle: f64) {
        let axis = second - first;
        if first.x.is_finite()
            && first.y.is_finite()
            && first.z.is_finite()
            && second.x.is_finite()
            && second.y.is_finite()
            && second.z.is_finite()
            && angle.is_finite()
            && axis.length_squared() > f64::EPSILON
        {
            self.rotate_about_axis(first, axis, angle);
        }
    }

    /// Rotate using one of the CAD axis-selection modes.
    fn rotate_with_axis(&mut self, axis: RotationAxis, angle: f64) {
        match axis {
            RotationAxis::TwoPoint { first, second } => {
                self.rotate_about_line(first, second, angle)
            }
            RotationAxis::Entity { origin, direction }
            | RotationAxis::Last { origin, direction }
            | RotationAxis::View { origin, direction } => {
                self.rotate_about_axis(origin, direction, angle)
            }
            RotationAxis::XAxis { origin } => {
                self.rotate_about_axis(origin, Vector3::UNIT_X, angle)
            }
            RotationAxis::YAxis { origin } => {
                self.rotate_about_axis(origin, Vector3::UNIT_Y, angle)
            }
            RotationAxis::ZAxis { origin } => {
                self.rotate_about_axis(origin, Vector3::UNIT_Z, angle)
            }
        }
    }

    /// Apply the 3D CAD rotation axis selector.
    fn rotate3d(&mut self, axis: RotationAxis, angle: f64) {
        self.rotate_with_axis(axis, angle);
    }

    /// Apply a rotation around `axis` through `origin`.
    fn apply_rotation_with_origin(&mut self, axis: Vector3, angle: f64, origin: Vector3) {
        self.rotate_about_axis(origin, axis, angle);
    }

    /// Rotate from a reference point to a target point around `center` in the
    /// world XY plane.
    fn rotate_by_points(&mut self, center: Vector3, reference: Vector3, target: Vector3) {
        if let Some(angle) =
            rotate::angle_from_points(center, Vector3::UNIT_Z, reference, target)
        {
            self.rotate_about_axis(center, Vector3::UNIT_Z, angle);
        }
    }

    /// Rotate from a reference point to a target point around an arbitrary axis.
    fn rotate_about_axis_by_points(
        &mut self,
        center: Vector3,
        axis: Vector3,
        reference: Vector3,
        target: Vector3,
    ) {
        if let Some(angle) =
            rotate::angle_from_points(center, axis, reference, target)
        {
            self.rotate_about_axis(center, axis, angle);
        }
    }

    /// Apply uniform scaling
    fn apply_scaling(&mut self, scale: f64) {
        self.apply_transform(&Transform::from_scale(scale));
    }

    /// Apply non-uniform scaling
    fn apply_scaling_xyz(&mut self, scale: Vector3) {
        self.apply_transform(&Transform::from_scaling(scale));
    }

    /// Apply scaling with a specific origin point
    fn apply_scaling_with_origin(&mut self, scale: Vector3, origin: Vector3) {
        self.apply_transform(&Transform::from_scaling_with_origin(scale, origin));
    }

    /// Apply a mirror transform with entity-specific corrections
    ///
    /// Override this for entities that need post-processing after mirroring
    /// (e.g., arc angle swaps, bulge negation, face winding reversal).
    fn apply_mirror(&mut self, transform: &Transform) {
        if mirror::valid_transform(transform) {
            self.apply_transform(transform);
        }
    }

    /// Apply a reflection with explicit text and hatch policies.
    fn apply_mirror_with_options(&mut self, transform: &Transform, _options: MirrorOptions) {
        self.apply_mirror(transform);
    }

    /// Mirror the entity across the YZ plane (negate X coordinates)
    fn mirror_x(&mut self) {
        self.apply_mirror(&Transform::from_mirror_x());
    }

    /// Mirror the entity across the XZ plane (negate Y coordinates)
    fn mirror_y(&mut self) {
        self.apply_mirror(&Transform::from_mirror_y());
    }

    /// Mirror the entity across the XY plane (negate Z coordinates)
    fn mirror_z(&mut self) {
        self.apply_mirror(&Transform::from_mirror_z());
    }

    /// Mirror the entity across a line defined by two points (in the XY plane)
    fn mirror_about_line(&mut self, p1: Vector3, p2: Vector3) {
        self.mirror(p1, p2);
    }

    /// Planar MIRROR through the points' XY projections, preserving height.
    fn mirror(&mut self, first: Vector3, second: Vector3) {
        self.mirror_with_options(first, second, MirrorOptions::default());
    }

    /// Planar MIRROR with explicit text and hatch policies.
    fn mirror_with_options(&mut self, first: Vector3, second: Vector3, options: MirrorOptions) {
        self.apply_mirror_with_options(&Transform::from_mirror_line(first, second), options);
    }

    /// MIRROR3D across the selected world-space plane.
    fn mirror3d(&mut self, plane: MirrorPlane) {
        self.mirror3d_with_options(plane, MirrorOptions::default());
    }

    /// MIRROR3D with explicit text and hatch policies.
    fn mirror3d_with_options(&mut self, plane: MirrorPlane, options: MirrorOptions) {
        self.apply_mirror_with_options(&plane.transform(), options);
    }

    /// Mirror the entity across an arbitrary plane
    fn mirror_about_plane(&mut self, point: Vector3, normal: Vector3) {
        self.mirror3d(MirrorPlane::PointNormal { point, normal });
    }
}

/// Verbatim DWG record bytes of an entity (see [`EntityCommon::raw_record`]).
#[derive(Debug, Clone, PartialEq)]
pub struct RawRecord {
    /// Payload between the ModularShort length prefix and the CRC-16 trailer.
    pub data: Vec<u8>,
    /// R2010+ MC handle-stream size framing value.
    pub handle_bits: i64,
    /// Version the bytes were encoded for; passthrough is only valid for this exact target.
    pub version: crate::types::DxfVersion,
}

/// Native AC1009 fields which do not have a corresponding DXF entity field.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct R12EntityMetadata {
    /// Unsigned native viewport reference, including an explicitly stored zero.
    pub viewport: Option<u16>,
    /// Viewport references of ordered VERTEX/ATTRIB children followed by SEQEND.
    /// The final entry belongs to SEQEND and remains last when children are added.
    pub child_viewports: Vec<Option<u16>>,
}

/// Extended data and references carried by a vertex or sequence terminator.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SubentityData {
    /// Extended data (XDATA).
    pub extended_data: crate::xdata::ExtendedData,
    /// Reactor handles.
    pub reactors: Vec<Handle>,
    /// Extension dictionary handle.
    pub xdictionary_handle: Option<Handle>,
}

impl SubentityData {
    /// Whether the record carries no extended data, reactors, or extension dictionary.
    pub fn is_empty(&self) -> bool {
        self.extended_data.is_empty()
            && self.extended_data.raw_dwg_eed.is_empty()
            && self.reactors.is_empty()
            && matches!(self.xdictionary_handle, None | Some(Handle::NULL))
    }
}

/// Common entity data shared by all entities.
///
/// The fields most entities leave empty (reactors, extension dictionary, style
/// handles, proxy graphics, ...) live in [`EntityExtras`], which is only
/// allocated once one of them is written. They read and write as if they were
/// fields of this struct: `common.reactors.push(handle)`. Writing through a
/// mutable borrow allocates even when the value stays empty, so a pass over
/// many entities should look first (see [`has_extras`](Self::has_extras)).
///
/// With the `serde` feature, native references and flags are retained alongside
/// the public appearance fields. Older field-named input (such as JSON) without
/// these fields defaults optional references and `entity_mode` to `None`, and
/// flags to zero. Positional formats require a separate compatibility strategy.
/// Raw DWG records, graphic bytes and the derived data-store bit remain excluded.
#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(from = "wire::EntityCommon", into = "wire::EntityCommon"))]
pub struct EntityCommon {
    /// Unique handle
    pub handle: Handle,
    /// Layer name
    pub layer: String,
    /// DWG layer handle as read from the file. Preserved so consumers can tell
    /// an entity on layer "0" from one whose layer reference did not resolve
    /// (the DWG reader falls back to `layer = "0"` in that case).
    pub layer_handle: Option<Handle>,
    /// Color
    pub color: Color,
    /// Line weight
    pub line_weight: LineWeight,
    /// Linetype name (empty string = "ByLayer")
    pub linetype: String,
    /// DWG linetype handle. Preserved so R13/R14 entities can round-trip
    /// non-ByLayer linetypes even when the table name cannot be resolved.
    pub linetype_handle: Option<Handle>,
    /// Linetype scale factor (default 1.0)
    pub linetype_scale: f64,
    /// Transparency
    pub transparency: Transparency,
    /// Visibility flag
    pub invisible: bool,
    /// Extended data (XDATA)
    pub extended_data: crate::xdata::ExtendedData,
    /// Owner handle (soft pointer, code 330)
    pub owner_handle: Handle,
    /// Material flags (BB: 00=bylayer, 01=byblock, 10=reserved, 11=handle) — R2007+
    pub material_flags: u8,
    /// Shadow flags (RC) — R2007+
    pub shadow_flags: u8,
    /// Plotstyle flags (BB: 00=bylayer, 01=byblock, 10=reserved, 11=handle) — R2000+
    pub plotstyle_flags: u8,
    /// Entity mode (0=owned, 1=paper, 2=model) — raw DWG value for round-trip
    pub entity_mode: Option<u8>,
    /// R2013+ `has_ds_data` bit: the entity's modeler geometry (3DSOLID/REGION/
    /// BODY/SURFACE) is stored as a SAB blob in the `AcDb:AcDsPrototype_1b`
    /// data-store section rather than inline. Set by the DWG reader; the writer
    /// re-derives it from the presence of ACIS data. Not part of the logical
    /// model, so skipped for serde.
    pub has_ds_data: bool,
    /// The exact merged-stream bytes this entity was decoded from (DWG only),
    /// with the framing the writer needs to re-emit them verbatim.
    /// Set by the DWG reader; cleared by every mutable access (`get_entity_mut`,
    /// `entities_mut`) and by `add_entity`, and not carried over to a copy of
    /// the entity (`Clone`), so it is only ever present on an entity that is
    /// byte-for-byte what the source file contained. The writer copies such
    /// records instead of re-encoding them (same target version only).
    pub raw_record: Option<std::sync::Arc<RawRecord>>,
    /// The box of the rarely set fields, `None` until one of them is written.
    /// It is public so that code which accounts for every field can take this
    /// struct and [`EntityExtras`] apart without `..`; to read or write one
    /// field, use it as a field of this struct.
    pub extras: Option<Box<EntityExtras>>,
}

/// The fields of [`EntityCommon`] that are empty on nearly every entity.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityExtras {
    /// Named/color-book identity from DXF group code 430.
    pub color_name: Option<String>,
    /// Raw entity graphic data bytes (stored for DWG round-trip; None otherwise).
    pub graphic_data: Option<Vec<u8>>,
    /// Reactor handles — objects attached as reactors ({ACAD_REACTORS})
    pub reactors: Vec<Handle>,
    /// Extended dictionary handle ({ACAD_XDICTIONARY}) — hard-owner handle to a Dictionary
    pub xdictionary_handle: Option<Handle>,
    /// AcDbColor object handle for a color-book color — R2004+.
    pub color_book_handle: Option<Handle>,
    /// Full visual-style override handle — R2010+; DXF code 348.
    pub full_visual_style_handle: Option<Handle>,
    /// Face visual-style override handle — R2010+.
    pub face_visual_style_handle: Option<Handle>,
    /// Edge visual-style override handle — R2010+.
    pub edge_visual_style_handle: Option<Handle>,
    /// Material handle (only valid when material_flags == 0b11) — R2007+; DXF code 347.
    pub material_handle: Option<Handle>,
    /// Plotstyle handle (only valid when plotstyle_flags == 0b11) — R2000+
    pub plotstyle_handle: Option<Handle>,
    /// Native AC1009 viewport references retained across edits and DWG writes.
    pub r12_metadata: Option<R12EntityMetadata>,
}

impl EntityExtras {
    pub(crate) const EMPTY: Self = Self {
        color_name: None,
        graphic_data: None,
        reactors: Vec::new(),
        xdictionary_handle: None,
        color_book_handle: None,
        full_visual_style_handle: None,
        face_visual_style_handle: None,
        edge_visual_style_handle: None,
        material_handle: None,
        plotstyle_handle: None,
        r12_metadata: None,
    };
}

impl Default for EntityExtras {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl std::ops::Deref for EntityCommon {
    type Target = EntityExtras;

    fn deref(&self) -> &EntityExtras {
        static EMPTY: EntityExtras = EntityExtras::EMPTY;
        self.extras.as_deref().unwrap_or(&EMPTY)
    }
}

impl std::ops::DerefMut for EntityCommon {
    fn deref_mut(&mut self) -> &mut EntityExtras {
        self.extras.get_or_insert_with(|| Box::new(EntityExtras::EMPTY))
    }
}

/// The serialized form of [`super::EntityCommon`]: every field side by side.
#[cfg(feature = "serde")]
mod wire {
    use super::{Color, Handle, LineWeight, R12EntityMetadata, Transparency};

    #[derive(serde::Serialize, serde::Deserialize)]
    pub(super) struct EntityCommon {
        handle: Handle,
        layer: String,
        #[serde(default)]
        layer_handle: Option<Handle>,
        color: Color,
        line_weight: LineWeight,
        linetype: String,
        #[serde(default)]
        linetype_handle: Option<Handle>,
        linetype_scale: f64,
        #[serde(default)]
        transparency: Transparency,
        #[serde(default)]
        color_name: Option<String>,
        invisible: bool,
        extended_data: crate::xdata::ExtendedData,
        reactors: Vec<Handle>,
        xdictionary_handle: Option<Handle>,
        owner_handle: Handle,
        #[serde(default)]
        color_book_handle: Option<Handle>,
        full_visual_style_handle: Option<Handle>,
        #[serde(default)]
        face_visual_style_handle: Option<Handle>,
        #[serde(default)]
        edge_visual_style_handle: Option<Handle>,
        #[serde(default)]
        material_flags: u8,
        #[serde(default)]
        material_handle: Option<Handle>,
        #[serde(default)]
        shadow_flags: u8,
        #[serde(default)]
        plotstyle_flags: u8,
        #[serde(default)]
        plotstyle_handle: Option<Handle>,
        #[serde(default)]
        entity_mode: Option<u8>,
        #[serde(default)]
        r12_metadata: Option<R12EntityMetadata>,
    }

    impl From<super::EntityCommon> for EntityCommon {
        fn from(mut common: super::EntityCommon) -> Self {
            let extras = common.extras.take().map_or(super::EntityExtras::EMPTY, |extras| *extras);
            Self {
                handle: common.handle,
                layer: common.layer,
                layer_handle: common.layer_handle,
                color: common.color,
                line_weight: common.line_weight,
                linetype: common.linetype,
                linetype_handle: common.linetype_handle,
                linetype_scale: common.linetype_scale,
                transparency: common.transparency,
                color_name: extras.color_name,
                invisible: common.invisible,
                extended_data: common.extended_data,
                reactors: extras.reactors,
                xdictionary_handle: extras.xdictionary_handle,
                owner_handle: common.owner_handle,
                color_book_handle: extras.color_book_handle,
                full_visual_style_handle: extras.full_visual_style_handle,
                face_visual_style_handle: extras.face_visual_style_handle,
                edge_visual_style_handle: extras.edge_visual_style_handle,
                material_flags: common.material_flags,
                material_handle: extras.material_handle,
                shadow_flags: common.shadow_flags,
                plotstyle_flags: common.plotstyle_flags,
                plotstyle_handle: extras.plotstyle_handle,
                entity_mode: common.entity_mode,
                r12_metadata: extras.r12_metadata,
            }
        }
    }

    impl From<EntityCommon> for super::EntityCommon {
        fn from(wire: EntityCommon) -> Self {
            let extras = super::EntityExtras {
                color_name: wire.color_name,
                graphic_data: None,
                reactors: wire.reactors,
                xdictionary_handle: wire.xdictionary_handle,
                color_book_handle: wire.color_book_handle,
                full_visual_style_handle: wire.full_visual_style_handle,
                face_visual_style_handle: wire.face_visual_style_handle,
                edge_visual_style_handle: wire.edge_visual_style_handle,
                material_handle: wire.material_handle,
                plotstyle_handle: wire.plotstyle_handle,
                r12_metadata: wire.r12_metadata,
            };
            let mut common = Self {
                handle: wire.handle,
                layer: wire.layer,
                layer_handle: wire.layer_handle,
                color: wire.color,
                line_weight: wire.line_weight,
                linetype: wire.linetype,
                linetype_handle: wire.linetype_handle,
                linetype_scale: wire.linetype_scale,
                transparency: wire.transparency,
                invisible: wire.invisible,
                extended_data: wire.extended_data,
                owner_handle: wire.owner_handle,
                material_flags: wire.material_flags,
                shadow_flags: wire.shadow_flags,
                plotstyle_flags: wire.plotstyle_flags,
                entity_mode: wire.entity_mode,
                has_ds_data: false,
                raw_record: None,
                extras: Some(Box::new(extras)),
            };
            common.release_empty_extras();
            common
        }
    }
}

impl Clone for EntityCommon {
    /// A copy of the entity, without [`raw_record`](Self::raw_record).
    ///
    /// The record is what the entity was read from, and the DWG writer copies
    /// it instead of encoding the entity. A copy is a new value that its
    /// holder changes field by field and may store back in the document: if
    /// it carried the record, the drawing would be saved as it was before the
    /// change.
    fn clone(&self) -> Self {
        let Self {
            handle,
            layer,
            layer_handle,
            color,
            line_weight,
            linetype,
            linetype_handle,
            linetype_scale,
            transparency,
            invisible,
            extended_data,
            owner_handle,
            material_flags,
            shadow_flags,
            plotstyle_flags,
            entity_mode,
            has_ds_data,
            raw_record: _,
            extras,
        } = self;
        Self {
            handle: *handle,
            layer: layer.clone(),
            layer_handle: *layer_handle,
            color: *color,
            line_weight: *line_weight,
            linetype: linetype.clone(),
            linetype_handle: *linetype_handle,
            linetype_scale: *linetype_scale,
            transparency: *transparency,
            invisible: *invisible,
            extended_data: extended_data.clone(),
            owner_handle: *owner_handle,
            material_flags: *material_flags,
            shadow_flags: *shadow_flags,
            plotstyle_flags: *plotstyle_flags,
            entity_mode: *entity_mode,
            has_ds_data: *has_ds_data,
            raw_record: None,
            extras: extras.as_ref().filter(|extras| ***extras != EntityExtras::EMPTY).cloned(),
        }
    }
}

impl PartialEq for EntityCommon {
    /// Equality of the entity data. [`raw_record`](Self::raw_record) is a
    /// cache of the source bytes, not part of that data: an entity and its
    /// copy are equal.
    fn eq(&self, other: &Self) -> bool {
        let Self {
            handle,
            layer,
            layer_handle,
            color,
            line_weight,
            linetype,
            linetype_handle,
            linetype_scale,
            transparency,
            invisible,
            extended_data,
            owner_handle,
            material_flags,
            shadow_flags,
            plotstyle_flags,
            entity_mode,
            has_ds_data,
            raw_record: _,
            extras,
        } = self;
        *handle == other.handle
            && *layer == other.layer
            && *layer_handle == other.layer_handle
            && *color == other.color
            && *line_weight == other.line_weight
            && *linetype == other.linetype
            && *linetype_handle == other.linetype_handle
            && *linetype_scale == other.linetype_scale
            && *transparency == other.transparency
            && *invisible == other.invisible
            && *extended_data == other.extended_data
            && *owner_handle == other.owner_handle
            && *material_flags == other.material_flags
            && *shadow_flags == other.shadow_flags
            && *plotstyle_flags == other.plotstyle_flags
            && *entity_mode == other.entity_mode
            && *has_ds_data == other.has_ds_data
            && (extras.is_none() && other.extras.is_none() || **self == **other)
    }
}

impl EntityCommon {
    fn preserve_storage_data_from(&mut self, source: &Self) {
        if self.has_extras() || source.has_extras() {
            self.graphic_data = source.graphic_data.clone();
            self.r12_metadata = source.r12_metadata.clone();
        }
        self.has_ds_data = source.has_ds_data;
    }

    /// Create new common entity data with defaults
    pub fn new() -> Self {
        EntityCommon {
            raw_record: None,
            extras: None,
            handle: Handle::NULL,
            layer: "0".to_string(),
            layer_handle: None,
            color: Color::ByLayer,
            line_weight: LineWeight::ByLayer,
            linetype: String::new(),
            linetype_handle: None,
            linetype_scale: 1.0,
            transparency: Transparency::BY_LAYER,
            invisible: false,
            extended_data: crate::xdata::ExtendedData::new(),
            owner_handle: Handle::NULL,
            material_flags: 0,
            shadow_flags: 0,
            plotstyle_flags: 0,
            entity_mode: None,
            has_ds_data: false,
        }
    }

    /// Whether the rarely set fields are allocated. `false` means that all of
    /// them are empty.
    pub fn has_extras(&self) -> bool {
        self.extras.is_some()
    }

    /// Give the memory of the rarely set fields back when all of them are empty.
    pub fn release_empty_extras(&mut self) {
        if self.extras.as_deref().is_some_and(|extras| *extras == EntityExtras::EMPTY) {
            self.extras = None;
        }
    }

    /// Create with a specific layer
    pub fn with_layer(layer: impl Into<String>) -> Self {
        EntityCommon {
            layer: layer.into(),
            ..Self::new()
        }
    }

    /// Check whether a linetype name is set (not empty and not "ByLayer")
    pub fn has_linetype(&self) -> bool {
        !self.linetype.is_empty() && self.linetype != "ByLayer"
    }
}

impl Default for EntityCommon {
    fn default() -> Self {
        Self::new()
    }
}

/// Enumeration of all entity types for type-safe storage
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[whichever::dispatch(Entity, from = false)]
pub enum EntityType {
    /// Point entity
    Point(Point),
    /// Line entity
    Line(Line),
    /// Circle entity
    Circle(Circle),
    /// Arc entity
    Arc(Arc),
    /// Ellipse entity
    #[dispatch(deref)]
    Ellipse(Box<Ellipse>),
    /// 3D Polyline entity
    Polyline(Polyline),
    /// 2D Polyline entity (heavy polyline)
    #[dispatch(deref)]
    Polyline2D(Box<Polyline2D>),
    /// 3D Polyline entity (new style)
    #[dispatch(deref)]
    Polyline3D(Box<Polyline3D>),
    /// Lightweight polyline entity
    LwPolyline(LwPolyline),
    /// Text entity
    #[dispatch(deref)]
    Text(Box<Text>),
    /// Multi-line text entity
    #[dispatch(deref)]
    MText(Box<MText>),
    /// Spline entity
    #[dispatch(deref)]
    Spline(Box<Spline>),
    /// Helix entity (spline-derived 3D spiral)
    #[dispatch(deref)]
    Helix(Box<Helix>),
    /// Dimension entity
    #[dispatch(deref)]
    Dimension(Box<Dimension>),
    /// Hatch entity
    #[dispatch(deref)]
    Hatch(Box<Hatch>),
    /// Solid entity
    #[dispatch(deref)]
    Solid(Box<Solid>),
    /// 3D Face entity
    #[dispatch(deref)]
    Face3D(Box<Face3D>),
    /// Insert entity (block reference)
    #[dispatch(deref)]
    Insert(Box<Insert>),
    /// Block entity (block definition start)
    #[dispatch(deref)]
    Block(Box<Block>),
    /// BlockEnd entity (block definition end)
    BlockEnd(BlockEnd),
    /// Ray entity (semi-infinite line)
    Ray(Ray),
    /// XLine entity (construction line, infinite)
    XLine(XLine),
    /// Viewport entity (paper space viewport)
    #[dispatch(deref)]
    Viewport(Box<Viewport>),
    /// Attribute definition entity
    #[dispatch(deref)]
    AttributeDefinition(Box<AttributeDefinition>),
    /// Attribute entity (block attribute instance)
    #[dispatch(deref)]
    AttributeEntity(Box<AttributeEntity>),
    /// Leader entity
    #[dispatch(deref)]
    Leader(Box<Leader>),
    /// MultiLeader entity
    #[dispatch(deref)]
    MultiLeader(Box<MultiLeader>),
    /// MLine (multiline) entity
    #[dispatch(deref)]
    MLine(Box<MLine>),
    /// Mesh entity
    #[dispatch(deref)]
    Mesh(Box<Mesh>),
    /// RasterImage entity
    #[dispatch(deref)]
    RasterImage(Box<RasterImage>),
    /// Solid3D entity
    #[dispatch(deref)]
    Solid3D(Box<Solid3D>),
    /// Region entity
    #[dispatch(deref)]
    Region(Box<Region>),
    /// Body entity
    #[dispatch(deref)]
    Body(Box<Body>),
    /// Surface entity (ACAD_SURFACE family: lofted/swept/extruded/etc.)
    #[dispatch(deref)]
    Surface(Box<Surface>),
    /// Table entity
    #[dispatch(deref)]
    Table(Box<Table>),
    /// Tolerance entity (geometric tolerancing)
    #[dispatch(deref)]
    Tolerance(Box<Tolerance>),
    /// PolyfaceMesh entity
    #[dispatch(deref)]
    PolyfaceMesh(Box<PolyfaceMesh>),
    /// Wipeout entity
    #[dispatch(deref)]
    Wipeout(Box<Wipeout>),
    /// Shape entity
    #[dispatch(deref)]
    Shape(Box<Shape>),
    /// Underlay entity (PDF, DWF, DGN)
    #[dispatch(deref)]
    Underlay(Box<Underlay>),
    /// End-of-sequence marker
    Seqend(Seqend),
    /// OLE2 embedded object
    #[dispatch(deref)]
    Ole2Frame(Box<Ole2Frame>),
    /// Polygon mesh (3D surface mesh)
    PolygonMesh(PolygonMeshEntity),
    /// Light entity (point / spot / distant light source)
    #[dispatch(deref)]
    Light(Box<Light>),
    #[dispatch(deref)]
    SectionSymbol(Box<SectionSymbol>),
    #[dispatch(deref)]
    ViewBorder(Box<ViewBorder>),
    /// Structured class-based and legacy entities.
    #[dispatch(deref)]
    Extended(Box<ExtendedEntity>),
    /// Unknown / unsupported entity type (common fields only)
    #[dispatch(deref)]
    Unknown(Box<UnknownEntity>),
}

impl EntityType {
    /// Restore storage-only data omitted from serde after editing the public
    /// representation of an entity. Serialized common references and flags keep
    /// their edited values, including `None` and zero. For legacy R12 editing,
    /// source `r12_metadata` is still restored even though it is serialized.
    /// The source `raw_record` replay cache is not restored.
    /// The source and destination must have the same variant and identity;
    /// callers remain responsible for that check.
    pub fn preserve_storage_data_from(&mut self, source: &Self) {
        self.common_mut()
            .preserve_storage_data_from(source.common());
        match (self, source) {
            (Self::Extended(value), Self::Extended(source)) => {
                value.data.preserve_storage_data_from(&source.data);
            }
            (Self::Unknown(value), Self::Unknown(source)) => {
                value.raw_dwg_data = source.raw_dwg_data.clone();
                value.raw_dxf_codes = source.raw_dxf_codes.clone();
                value.dwg_source_version = source.dwg_source_version;
            }
            _ => {}
        }
    }

    /// Get a reference to the entity trait object
    pub fn as_entity(&self) -> &dyn Entity {
        self
    }

    /// Get a mutable reference to the entity trait object
    pub fn as_entity_mut(&mut self) -> &mut dyn Entity {
        self
    }

    /// Get a reference to the entity's common data
    pub fn common(&self) -> &EntityCommon {
        Entity::common(self)
    }

    /// Get a mutable reference to the entity's common data
    pub fn common_mut(&mut self) -> &mut EntityCommon {
        Entity::common_mut(self)
    }

    /// The proxy-graphics bytes this entity saved, whatever its class.
    ///
    /// An ACAD_PROXY_ENTITY keeps them in its proxy data; every other class (native, AEC, registered
    /// class, unknown) keeps them in the common data (DXF 92 and 310, DWG graphic data). The proxy
    /// data wins when both are there. Empty data counts as none.
    pub fn proxy_graphics_bytes(&self) -> Option<Vec<u8>> {
        if let EntityType::Extended(extended) = self {
            if let ExtendedEntityData::Proxy(proxy) = &extended.data {
                let data = proxy.graphics.data();
                if !data.is_empty() {
                    return Some(data);
                }
            }
        }
        self.common()
            .graphic_data
            .clone()
            .filter(|data| !data.is_empty())
    }

    /// The saved graphics decoded with limits, whatever the entity's class. None when it saved none.
    pub fn checked_proxy_graphics(
        &self,
    ) -> Option<Result<CheckedProxyGraphics, ProxyGraphicError>> {
        Some(CheckedProxyGraphics::decode_checked(
            &self.proxy_graphics_bytes()?,
        ))
    }
}

#[cfg(test)]
mod storage_data_tests {
    use super::*;

    #[test]
    fn public_record_edit_can_preserve_opaque_entity_data() {
        let mut source = UnknownEntity::new("CUSTOM_ENTITY");
        source.common.graphic_data = Some(vec![1, 2, 3]);
        source.raw_dwg_data = Some(vec![4, 5, 6]);
        source.raw_dxf_codes = Some(vec![(100, "payload".into())]);
        let source = EntityType::Unknown(Box::new(source));

        let mut edited = source.clone();
        if let EntityType::Unknown(value) = &mut edited {
            value.common.layer = "Edited".into();
            value.common.graphic_data = None;
            value.raw_dwg_data = None;
            value.raw_dxf_codes = None;
        }
        edited.preserve_storage_data_from(&source);

        let EntityType::Unknown(edited) = edited else {
            panic!("expected EntityType::Unknown")
        };
        assert_eq!(edited.common.layer, "Edited");
        assert_eq!(edited.common.graphic_data, Some(vec![1, 2, 3]));
        assert_eq!(edited.raw_dwg_data, Some(vec![4, 5, 6]));
        assert_eq!(edited.raw_dxf_codes, Some(vec![(100, "payload".into())]));
    }

    #[test]
    fn rare_fields_are_allocated_on_the_first_write_only() {
        let untouched = EntityCommon::new();
        assert!(untouched.reactors.is_empty() && untouched.xdictionary_handle.is_none());
        assert!(!untouched.has_extras());

        let mut common = EntityCommon::new();
        common.reactors.push(Handle::new(0x2A));
        assert_eq!(common.reactors, [Handle::new(0x2A)]);
        assert_ne!(common, untouched);
        assert_eq!(common.clone(), common);

        // Written and cleared again is the same as never written.
        common.reactors.clear();
        assert!(common.has_extras());
        assert_eq!(common, untouched);
        assert!(!common.clone().has_extras());
        common.release_empty_extras();
        assert!(!common.has_extras());
    }

    #[test]
    fn a_read_dwg_allocates_no_empty_extras() {
        let mut document = crate::CadDocument::new();
        document.add_entity(EntityType::Line(Line::new())).expect("line added");
        let bytes = crate::DwgWriter::write_to_vec(&document).expect("write");
        let read = crate::DwgReader::from_stream(std::io::Cursor::new(bytes)).read().expect("read");
        assert!(read.entities().count() > 0);
        assert!(read.entities().all(|entity| !entity.common().has_extras()));
    }

    #[test]
    fn entity_type_stays_narrow() {
        let size = size_of::<EntityType>();
        assert!(size <= 264, "EntityType is {size} bytes");
        let size = size_of::<EntityCommon>();
        assert!(size <= 176, "EntityCommon is {size} bytes");
    }
}
