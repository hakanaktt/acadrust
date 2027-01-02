//! Non-graphical objects (OBJECTS section)
//!
//! Objects are non-graphical elements in a DXF file, such as dictionaries,
//! layouts, groups, and other organizational structures.

mod associative;
mod block_visibility;
mod class_object;
mod data_objects;
mod dgn_linestyle;
mod dictionary_variable;
mod dynamic_block;
mod field;
mod group;
mod image_definition;
mod mlinestyle;
mod multileader_style;
mod object_context_data;
pub(crate) mod object_data;
mod plot_settings;
mod scale;
pub(crate) mod semantic_property;
mod sort_entities_table;
mod stub_objects;
mod table_style;
mod table_entity_roundtrip;
pub(crate) use table_entity_roundtrip::{
    prepare_dwg_mixed_cells, prepare_table_entity_roundtrip, prepare_table_recompose_data,
    restore_dwg_mixed_cells, restore_table_entity_roundtrip, validate_dwg_mixed_cells, ReadCell,
};
mod xrecord;

pub use associative::*;
pub use block_visibility::{
    BlockEvalValue, BlockParameterConnection, BlockParameterPropertyInfo, BlockVisibilityParameter,
    BlockVisibilityState,
};
pub use class_object::{
    AcMeCommandHistory, AcMeScope, AcMeStateManager, ClassObject, ClassObjectData,
    ContextDataEntry, ContextDataManager, ContextDataSubManager, CsacDocumentOptions, CurvePath,
    DataLink, DataLinkCustomData, DataTable, DataTableCellType, DataTableColumn, DataTableValue,
    DetailViewStyle, GeoMapImage, GradientBackground, GroundPlaneBackground, IblBackground,
    ImageBackground, LayerFilter, LightList, LightListEntry, MentalRayRenderSettings,
    ModelDocViewStyle, MotionPath, NavisworksModelDefinition, PartialViewingIndex,
    PartialViewingIndexEntry, PersistentSubentityManager, PointCloudColorMap, PointCloudColorRamp,
    PointCloudDefinition, PointCloudDefinitionReactor, PointCloudRampColor, PointPath,
    RapidRtRenderSettings, RenderEntry, RenderEnvironment, RenderGlobal, RenderSettings,
    SectionGeometrySettings, SectionManager, SectionSettings, SectionTypeSettings,
    SectionViewStyle, SkyLightBackground, SolidBackground, SpatialIndex, Sun, SunStudy,
    SunStudyDate, TvDeviceProperties, VbaProject, ViewRep, ViewRepBlockPath, ViewRepBlockPathEntry,
    ViewRepGuid, ViewRepModelGeometry, ViewRepModelSpaceSource, ViewRepModelSpaceViewSelectionSet,
    ViewRepObjectPath, ViewRepOrientation, ViewRepSectionDefinition, ViewRepSketch,
    ViewRepSketchGeometry, ViewRepSketchReference, ViewRepSourceManager, ViewRepStandard,
    VisualLispData, VisualLispValue,
};
pub use data_objects::{
    BreakData, BreakPointReference, CellStyleMap, DataObject, DataObjectData, IdBuffer, Index,
    LayerIndex, LayerIndexEntry, PartialViewingFilter, TableGeometry, TableGeometryCell,
};
pub use dgn_linestyle::{
    DgnLineStyleData, DgnLineStyleObject, DgnLsComponent, DgnLsComponentData, DgnLsComponentType,
    DgnLsCompoundComponent, DgnLsCompoundEntry, DgnLsDefinition, DgnLsInternalComponent,
    DgnLsPhaseMode, DgnLsPointComponent, DgnLsStroke, DgnLsStrokePattern, DgnLsSymbolComponent,
    DgnLsSymbolReference,
};
pub use dictionary_variable::DictionaryVariable;
pub(crate) use dynamic_block::is_purge_preventer;
pub use dynamic_block::{
    is_dynamic_block_object_name, BlockAction, BlockActionOffsets, BlockActionWithBasePoint,
    BlockAlignmentParameter, BlockAngularConstraintParameter,
    BlockAngularConstraintParameterEntity, BlockArrayAction, BlockBasePointAction,
    BlockBasePointParameter, BlockConnection, BlockConstraintParameter,
    BlockDistanceConstraintParameter, BlockElement, BlockEvalExpression, BlockEvaluationEdge,
    BlockEvaluationGraph, BlockEvaluationNode, BlockFlipAction, BlockFlipGrip, BlockFlipParameter,
    BlockGrip, BlockGripExpression, BlockLinearConstraintParameter, BlockLinearParameter,
    BlockLookupAction, BlockLookupColumn, BlockLookupParameter, BlockMoveAction,
    BlockOnePointParameter, BlockOrientedGrip, BlockParameter, BlockParameterDependencyBody,
    BlockParameterProperty, BlockParameterValueSet, BlockPointParameter, BlockPolarParameter,
    BlockPolarStretchAction, BlockPropertiesTable, BlockPropertiesTableField,
    BlockPropertiesTableValue, BlockRepresentationData, BlockRotationParameter, BlockStretchAction,
    BlockStretchCode, BlockStretchHandle, BlockTwoPointParameter, BlockUserParameter,
    BlockXYParameter, DynamicBlockData, DynamicBlockObject, SolidHistory, SolidHistoryBoolean,
    SolidHistoryBox, SolidHistoryBrep, SolidHistoryChamfer, SolidHistoryCone, SolidHistoryCylinder,
    SolidHistoryFillet, SolidHistoryLoft, SolidHistoryLoftOptions, SolidHistoryLoftParameters,
    SolidHistoryNodeBase, SolidHistoryOperation, SolidHistoryPyramid, SolidHistoryRevolve,
    SolidHistorySphere, SolidHistorySubentColor, SolidHistorySubentMaterial, SolidHistorySweep, SolidHistoryTorus,
    SolidHistoryTree,
};
pub use field::{Field, FieldChildValue, FieldList};
pub use group::Group;
pub use image_definition::{ImageDefinition, ImageDefinitionReactor, ResolutionUnit};
// UnderlayDefinition is a non-graphical object, defined alongside the underlay
// entity; re-exported here so it can back an ObjectType variant like its raster
// analogue ImageDefinition.
pub use crate::entities::underlay::UnderlayDefinition;
pub use mlinestyle::{MLineStyle, MLineStyleElement, MLineStyleFlags};
pub use multileader_style::{
    BlockContentConnectionType, LeaderContentType, LeaderDrawOrderType,
    LeaderLinePropertyOverrideFlags, MultiLeaderDrawOrderType, MultiLeaderPathType,
    MultiLeaderPropertyOverrideFlags, MultiLeaderStyle, TextAlignmentType, TextAngleType,
    TextAttachmentDirectionType, TextAttachmentType,
};
pub use object_context_data::{
    DimContext, DimSubtype, EmbeddedMTextContext, HatchLoopContext, HatchScaleContext,
    HatchViewContext, LeaderContext, MTextAttributeContext, MTextColumns, MTextContext,
    ObjectContextData, ObjectContextKind,
};
pub use object_data::{
    ObjectDataAttachment, ObjectDataDescriptor, ObjectDataDictionary, ObjectDataField,
    ObjectDataRecord, ObjectDataTable, ObjectDataType, ObjectDataValue, OBJECT_DATA_DICTIONARY_KEY,
};
pub use plot_settings::{
    PaperMargin, PlotFlags, PlotPaperUnits, PlotRotation, PlotSettings, PlotType, PlotWindow,
    ScaledType, ShadePlotMode, ShadePlotResolutionLevel,
};
pub use scale::Scale;
pub use semantic_property::{
    ProxyObject, ProxyObjectReference, ProxyPayload, ProxyPayloadEncoding, ProxyPayloadRecord,
    ProxyReferenceKind, RegisteredClassObject, SemanticProperty, SemanticPropertyValue,
};
pub use sort_entities_table::{SortEntitiesTable, SortEntsEntry};
pub(crate) use stub_objects::{restore_visual_style_roundtrip, store_visual_style_roundtrip};
pub use stub_objects::{
    BookColor, DictionaryWithDefault, GeoData, GeoDataMeshFace, GeoDataMeshPoint, Material,
    MaterialColor, MaterialMap, MaterialProceduralValue, MaterialTexture, PlaceHolder,
    RasterVariables, SpatialFilter, StubObject, VisualStyle, VisualStyleProperty,
    VisualStylePropertyValue, WipeoutVariables,
};
pub(crate) use table_style::{
    apply_cell_style_to_row, prepare_table_style_cell_maps, prepare_table_style_templates,
    restore_table_style_roundtrip,
    row_cell_style,
    store_table_style_roundtrip,
};
pub use table_style::{
    CellAlignment, NamedTableCellStyle, RowCellStyle, TableBorderPropertyFlags, TableBorderType,
    TableCellBorder, TableCellStyleData, TableCellStylePropertyFlags, TableContentFormat,
    TableFlowDirection, TableGridFormat, TableStyle, TableStyleFlags, is_row_cell_style,
    CELL_CLASS_DATA, CELL_CLASS_LABEL, DATA_CELL_STYLE, HEADER_CELL_STYLE, TABLE_GRID_EDGES,
    TITLE_CELL_STYLE,
};
pub use xrecord::{
    DictionaryCloningFlags, KnownXRecordKind, XRecord, XRecordEntry, XRecordSection, XRecordValue,
    XRecordValueType,
};

use crate::types::Handle;

/// Dictionary object - stores key-value pairs of object handles
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Dictionary {
    /// Unique handle
    pub handle: Handle,
    /// Owner handle (soft pointer)
    pub owner: Handle,
    /// Dictionary entries (key -> handle)
    pub entries: Vec<(String, Handle)>,
    /// Entry keys that were encoded as hard-owner references (DXF code 360)
    /// even when `hard_owner` is false.
    #[cfg_attr(feature = "serde", serde(default))]
    pub hard_owner_entries: Vec<String>,
    /// Duplicate record cloning flag
    pub duplicate_cloning: i16,
    /// Hard owner flag
    pub hard_owner: bool,
    /// Reactor handles ({ACAD_REACTORS})
    pub reactors: Vec<Handle>,
    /// Extended dictionary handle ({ACAD_XDICTIONARY})
    pub xdictionary_handle: Option<Handle>,
}

impl Dictionary {
    /// Create a new dictionary
    pub fn new() -> Self {
        Self {
            handle: Handle::NULL,
            owner: Handle::NULL,
            entries: Vec::new(),
            hard_owner_entries: Vec::new(),
            duplicate_cloning: 1,
            hard_owner: false,
            reactors: Vec::new(),
            xdictionary_handle: None,
        }
    }

    /// Add an entry to the dictionary
    pub fn add_entry(&mut self, key: impl Into<String>, handle: Handle) {
        self.entries.push((key.into(), handle));
    }

    /// Insert or replace an entry by key (case-insensitive).
    /// If an entry with this key already exists, its handle is replaced in-place
    /// and the previous handle is returned.
    pub fn insert(&mut self, key: impl Into<String>, handle: Handle) -> Option<Handle> {
        let key_str = key.into();
        if let Some((_, h)) = self
            .entries
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(&key_str))
        {
            let old = *h;
            *h = handle;
            Some(old)
        } else {
            self.entries.push((key_str, handle));
            None
        }
    }

    /// Alias for [`insert`].
    #[inline]
    pub fn set(&mut self, key: impl Into<String>, handle: Handle) -> Option<Handle> {
        self.insert(key, handle)
    }

    /// Check if the dictionary contains a specific key (case-insensitive).
    #[inline]
    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Remove an entry by key (case-insensitive).
    /// Returns the removed handle if found, and cleans up any hard-ownership flag.
    pub fn remove(&mut self, key: &str) -> Option<Handle> {
        let pos = self
            .entries
            .iter()
            .position(|(k, _)| k.eq_ignore_ascii_case(key))?;
        let (_, handle) = self.entries.remove(pos);
        self.hard_owner_entries
            .retain(|name| !name.eq_ignore_ascii_case(key));
        Some(handle)
    }

    /// Remove an entry by key (case-insensitive).
    /// Returns the removed key and handle if found, and cleans up any hard-ownership flag.
    pub fn remove_entry(&mut self, key: &str) -> Option<(String, Handle)> {
        let pos = self
            .entries
            .iter()
            .position(|(k, _)| k.eq_ignore_ascii_case(key))?;
        let (k, handle) = self.entries.remove(pos);
        self.hard_owner_entries
            .retain(|name| !name.eq_ignore_ascii_case(key));
        Some((k, handle))
    }

    /// Remove all entries and clear hard-ownership tracking.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.hard_owner_entries.clear();
    }

    /// Iterate over (key, handle) pairs.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Handle)> + '_ {
        self.entries.iter().map(|(k, h)| (k.as_str(), *h))
    }

    /// Iterate over keys.
    pub fn keys(&self) -> impl Iterator<Item = &str> + '_ {
        self.entries.iter().map(|(k, _)| k.as_str())
    }

    /// Iterate over handles.
    pub fn values(&self) -> impl Iterator<Item = Handle> + '_ {
        self.entries.iter().map(|(_, h)| *h)
    }

    /// Record whether a specific entry uses hard ownership.
    pub fn set_entry_hard_owner(&mut self, key: &str, hard_owner: bool) {
        self.hard_owner_entries
            .retain(|name| !name.eq_ignore_ascii_case(key));
        if hard_owner {
            self.hard_owner_entries.push(key.to_string());
        }
    }

    /// Return the per-entry ownership mode retained from DXF.
    pub fn is_entry_hard_owner(&self, key: &str) -> bool {
        self.hard_owner_entries
            .iter()
            .any(|name| name.eq_ignore_ascii_case(key))
    }

    /// Named-object-dictionary keys that must be written as hard-owner
    /// references (DXF code 360) even when the dictionary-wide hard-owner
    /// flag is clear. ACAD_FIELD owns the drawing's FIELDLIST; applications
    /// reject the file when it dangles (issue #63).
    ///
    /// Note: ACAD_PLOTSTYLENAME and ACAD_LAYOUT are intentionally NOT in
    /// this list - BricsCAD's own DXF export writes every NOD entry except
    /// ACAD_FIELD as a soft pointer (350), and hard-owning the plot style
    /// dictionary makes BricsCAD's audit reject the layers' PlotStyleName
    /// references (issue #51).
    pub fn is_canonical_hard_owner_key(key: &str) -> bool {
        matches!(key.to_ascii_uppercase().as_str(), "ACAD_FIELD")
    }

    /// Get a handle by key
    pub fn get(&self, key: &str) -> Option<Handle> {
        self.entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, h)| *h)
    }

    /// Get the number of entries
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Check if the dictionary is empty
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for Dictionary {
    fn default() -> Self {
        Self::new()
    }
}

/// Layout object - represents a layout (model space or paper space)
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Layout {
    /// Unique handle
    pub handle: Handle,
    /// Owner handle (soft pointer)
    pub owner: Handle,
    /// Layout name
    pub name: String,
    /// Layout flags
    pub flags: i16,
    /// Tab order
    pub tab_order: i16,
    /// Minimum limits
    pub min_limits: (f64, f64),
    /// Maximum limits
    pub max_limits: (f64, f64),
    /// Insertion base point
    pub insertion_base: (f64, f64, f64),
    /// Minimum extents
    pub min_extents: (f64, f64, f64),
    /// Maximum extents
    pub max_extents: (f64, f64, f64),
    /// Elevation (code 146)
    pub elevation: f64,
    /// UCS origin (codes 13/23/33)
    pub ucs_origin: (f64, f64, f64),
    /// UCS X axis direction (codes 16/26/36)
    pub ucs_x_axis: (f64, f64, f64),
    /// UCS Y axis direction (codes 17/27/37)
    pub ucs_y_axis: (f64, f64, f64),
    /// UCS orthographic type (code 76)
    pub ucs_ortho_type: i16,
    /// Associated block record handle
    pub block_record: Handle,
    /// Viewport handle
    pub viewport: Handle,
    /// Viewports associated with this layout (native DWG R2004+ list).
    pub viewports: Vec<Handle>,
    /// Base UCS for an orthographic layout UCS.
    pub base_ucs: Handle,
    /// Named UCS used by the layout.
    pub named_ucs: Handle,
    /// Reactor handles ({ACAD_REACTORS})
    pub reactors: Vec<Handle>,
    /// Extended dictionary handle ({ACAD_XDICTIONARY})
    pub xdictionary_handle: Option<Handle>,
    /// Raw DXF AcDbPlotSettings group-code pairs for round-trip preservation.
    /// Layouts embed PlotSettings in the DXF LAYOUT object; since our Layout
    /// struct does not duplicate all PlotSettings fields we capture the raw
    /// pairs on read and replay them verbatim on write.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub raw_plot_settings_codes: Option<Vec<(i32, String)>>,
    /// Physical paper width in mm (from embedded PlotSettings, code 44).
    /// Zero means unknown / not read from the file.
    pub paper_width: f64,
    /// Physical paper height in mm (from embedded PlotSettings, code 45).
    /// Zero means unknown / not read from the file.
    pub paper_height: f64,
    /// Plot rotation from PlotSettings (code 73): 0=none, 1=90°, 2=180°, 3=270°.
    pub plot_rotation: i16,
    /// Full embedded PlotSettings flags.
    pub plot_flags: PlotFlags,

    // ── Remaining embedded PlotSettings fields ──────────────────────────────
    // The LAYOUT object embeds a full PlotSettings record. Preserving only the
    // paper size left the sheet unsized in ACAD (rendered tiny in the corner
    // because the paper-size name / units / margins were dropped). Keep the rest
    // so the layout round-trips faithfully. See issue #156.
    pub plot_page_name: String,
    pub plot_printer_name: String,
    /// Paper-size name (e.g. "ISO_A4_(210.00_x_297.00_MM)"). ACAD renders the
    /// sheet from this; an empty name shows no/wrong paper.
    pub paper_size: String,
    pub plot_view_name: String,
    pub plot_style_sheet: String,
    pub plot_margin_left: f64,
    pub plot_margin_bottom: f64,
    pub plot_margin_right: f64,
    pub plot_margin_top: f64,
    pub plot_origin_x: f64,
    pub plot_origin_y: f64,
    pub plot_window_min_x: f64,
    pub plot_window_min_y: f64,
    pub plot_window_max_x: f64,
    pub plot_window_max_y: f64,
    /// Paper units (code 72): 0=inches, 1=mm, 2=pixels.
    pub plot_paper_units: i16,
    pub plot_type: i16,
    pub plot_scale_numerator: f64,
    pub plot_scale_denominator: f64,
    pub plot_scale_type: i16,
    pub plot_scale_factor: f64,
    pub paper_image_origin_x: f64,
    pub paper_image_origin_y: f64,
    pub shade_plot_mode: i16,
    pub shade_plot_resolution: i16,
    pub shade_plot_dpi: i16,
    /// Native DWG plot-view reference.
    pub plot_view_handle: Handle,
    /// Shade-plot visual-style reference (DXF code 333).
    pub visual_style_handle: Handle,
}

impl Layout {
    /// Create a new layout
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            handle: Handle::NULL,
            owner: Handle::NULL,
            name: name.into(),
            flags: 0,
            tab_order: 0,
            min_limits: (0.0, 0.0),
            max_limits: (0.0, 0.0),
            insertion_base: (0.0, 0.0, 0.0),
            min_extents: (0.0, 0.0, 0.0),
            max_extents: (12.0, 9.0, 0.0),
            elevation: 0.0,
            ucs_origin: (0.0, 0.0, 0.0),
            ucs_x_axis: (1.0, 0.0, 0.0),
            ucs_y_axis: (0.0, 1.0, 0.0),
            ucs_ortho_type: 0,
            block_record: Handle::NULL,
            viewport: Handle::NULL,
            viewports: Vec::new(),
            base_ucs: Handle::NULL,
            named_ucs: Handle::NULL,
            reactors: Vec::new(),
            xdictionary_handle: None,
            raw_plot_settings_codes: None,
            paper_width: 0.0,
            paper_height: 0.0,
            plot_rotation: 0,
            plot_flags: PlotFlags::default(),
            plot_page_name: String::new(),
            plot_printer_name: String::new(),
            paper_size: String::new(),
            plot_view_name: String::new(),
            plot_style_sheet: String::new(),
            plot_margin_left: 0.0,
            plot_margin_bottom: 0.0,
            plot_margin_right: 0.0,
            plot_margin_top: 0.0,
            plot_origin_x: 0.0,
            plot_origin_y: 0.0,
            plot_window_min_x: 0.0,
            plot_window_min_y: 0.0,
            plot_window_max_x: 0.0,
            plot_window_max_y: 0.0,
            plot_paper_units: 0,
            plot_type: 5,
            plot_scale_numerator: 1.0,
            plot_scale_denominator: 1.0,
            plot_scale_type: 0,
            plot_scale_factor: 1.0,
            paper_image_origin_x: 0.0,
            paper_image_origin_y: 0.0,
            shade_plot_mode: 0,
            shade_plot_resolution: 0,
            shade_plot_dpi: 300,
            plot_view_handle: Handle::NULL,
            visual_style_handle: Handle::NULL,
        }
    }
}

/// Object types
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ObjectType {
    /// Dictionary object
    Dictionary(Dictionary),
    /// Layout object
    Layout(Box<Layout>),
    /// XRecord object - extended data storage
    XRecord(XRecord),
    /// Group object - named collection of entities
    Group(Group),
    /// MLineStyle object - multiline style definition
    MLineStyle(MLineStyle),
    /// ImageDefinition object - raster image definition
    ImageDefinition(ImageDefinition),
    /// UnderlayDefinition object - PDF/DWF/DGN underlay file reference
    UnderlayDefinition(UnderlayDefinition),
    /// PlotSettings object - plot configuration
    PlotSettings(Box<PlotSettings>),
    /// MultiLeaderStyle object - multileader style definition
    MultiLeaderStyle(Box<MultiLeaderStyle>),
    /// TableStyle object - table style definition
    TableStyle(Box<TableStyle>),
    /// Standalone AcDbTableContent object.
    ///
    /// The binary/DXF payload is the same linked/formatted table-data tree
    /// embedded by modern ACAD_TABLE entities, so it deliberately reuses the
    /// complete semantic `Table` model.
    TableContent(Box<crate::entities::Table>),
    /// AcDbTableTemplate: a table style's starting table. Same table-data
    /// tree as `TableContent`; owned by the style (by its extension
    /// dictionary in DXF).
    TableTemplate(Box<crate::entities::Table>),
    /// Scale object - named scale definition
    Scale(Scale),
    /// Annotative per-object context data (`AcDb*ObjectContextData` leaf) — one
    /// per-scale representation of an annotative object.
    ObjectContextData(Box<ObjectContextData>),
    /// SortEntitiesTable object - entity draw order
    SortEntitiesTable(SortEntitiesTable),
    /// DictionaryVariable object - named variable in dictionary
    DictionaryVariable(DictionaryVariable),
    /// VisualStyle object
    VisualStyle(VisualStyle),
    /// Material object
    Material(Box<Material>),
    /// ImageDefinitionReactor object
    ImageDefinitionReactor(ImageDefinitionReactor),
    /// GeoData object
    GeoData(Box<GeoData>),
    /// SpatialFilter object
    SpatialFilter(Box<SpatialFilter>),
    /// RasterVariables object
    RasterVariables(RasterVariables),
    /// BookColor (DBCOLOR) object
    BookColor(BookColor),
    /// PlaceHolder object
    PlaceHolder(PlaceHolder),
    /// DictionaryWithDefault object
    DictionaryWithDefault(DictionaryWithDefault),
    /// WipeoutVariables object
    WipeoutVariables(WipeoutVariables),
    /// Dynamic-block visibility parameter.
    BlockVisibilityParameter(Box<BlockVisibilityParameter>),
    /// Dynamic-block parameter, grip, action or evaluation/history object.
    DynamicBlock(DynamicBlockObject),
    /// Associative network, dependency, action-body or action-parameter object.
    Associative(AssociativeObject),
    /// Class-registered non-graphical object with a native semantic payload.
    ClassObject(ClassObject),
    /// Database helper object carrying an index/filter/reference graph.
    DataObject(DataObject),
    /// Dynamic text field definition.
    Field(Box<Field>),
    /// Collection of field handles.
    FieldList(FieldList),
    /// Registered application object represented by typed DXF properties.
    RegisteredClass(Box<RegisteredClassObject>),
    /// DGN line-style definition or component object.
    DgnLineStyle(DgnLineStyleObject),
    /// Fixed ACAD proxy-object schema.
    ProxyObject(Box<ProxyObject>),
    /// Non-graphical object of the AEC base platform.
    #[cfg(feature = "aec")]
    Aec(crate::classes::ToolsetObject),
    /// Non-graphical object of the Architecture toolset.
    #[cfg(feature = "arch")]
    Arch(crate::classes::ToolsetObject),
    /// Non-graphical object of the Mep toolset.
    #[cfg(feature = "mep")]
    Mep(crate::classes::ToolsetObject),
    /// Non-graphical object of the Civil toolset.
    #[cfg(feature = "civil")]
    Civil(crate::classes::ToolsetObject),
    /// Non-graphical object of the Mechanical toolset.
    #[cfg(feature = "mechanical")]
    Mechanical(crate::classes::ToolsetObject),
    /// Non-graphical object of the Plant toolset.
    #[cfg(feature = "plant")]
    Plant(crate::classes::ToolsetObject),
    /// Non-graphical object of the Map toolset.
    #[cfg(feature = "map")]
    Map(crate::classes::ToolsetObject),
    /// Non-graphical object of the Raster toolset.
    #[cfg(feature = "raster")]
    Raster(crate::classes::ToolsetObject),
    /// Unknown object type (stored as raw data)
    Unknown {
        /// Object type name
        type_name: String,
        /// Object handle
        handle: Handle,
        /// Owner handle
        owner: Handle,
        /// Raw DXF object-specific group-code pairs.
        ///
        /// Each entry is `(group_code, value_string)`. When present the
        /// DXF writer emits the object type, handle, owner and these
        /// pairs, reproducing the original object content.
        #[cfg_attr(feature = "serde", serde(skip))]
        raw_dxf_codes: Option<Vec<(i32, String)>>,
        /// Raw DWG merged-stream bytes for verbatim round-trip reconstruction.
        /// Populated by the DWG reader for unrecognised non-entity objects.
        #[cfg_attr(feature = "serde", serde(skip))]
        raw_dwg_data: Option<Vec<u8>>,
        /// DWG handle-stream bit count (needed to reconstruct the correct split).
        raw_dwg_handle_bits: i64,
        /// DWG version the `raw_dwg_data` bytes were read from. Verbatim
        /// passthrough is only valid within the same encoding family; on an
        /// incompatible cross-version save the writer drops the object instead
        /// of emitting corrupt bytes. `None` = unknown source (e.g. DXF).
        #[cfg_attr(feature = "serde", serde(skip))]
        raw_dwg_version: Option<crate::types::DxfVersion>,
    },
}

impl ObjectType {

    /// The toolset record, for any toolset variant.
    pub fn toolset_record(&self) -> Option<(crate::classes::Toolset, &crate::classes::ToolsetObject)> {
        match self {
            #[cfg(feature = "aec")]
            Self::Aec(record) => Some((crate::classes::Toolset::Aec, record)),
            #[cfg(feature = "arch")]
            Self::Arch(record) => Some((crate::classes::Toolset::Arch, record)),
            #[cfg(feature = "mep")]
            Self::Mep(record) => Some((crate::classes::Toolset::Mep, record)),
            #[cfg(feature = "civil")]
            Self::Civil(record) => Some((crate::classes::Toolset::Civil, record)),
            #[cfg(feature = "mechanical")]
            Self::Mechanical(record) => Some((crate::classes::Toolset::Mechanical, record)),
            #[cfg(feature = "plant")]
            Self::Plant(record) => Some((crate::classes::Toolset::Plant, record)),
            #[cfg(feature = "map")]
            Self::Map(record) => Some((crate::classes::Toolset::Map, record)),
            #[cfg(feature = "raster")]
            Self::Raster(record) => Some((crate::classes::Toolset::Raster, record)),
            _ => None,
        }
    }

    /// The toolset record, for any toolset variant.
    pub fn toolset_record_mut(&mut self) -> Option<(crate::classes::Toolset, &mut crate::classes::ToolsetObject)> {
        match self {
            #[cfg(feature = "aec")]
            Self::Aec(record) => Some((crate::classes::Toolset::Aec, record)),
            #[cfg(feature = "arch")]
            Self::Arch(record) => Some((crate::classes::Toolset::Arch, record)),
            #[cfg(feature = "mep")]
            Self::Mep(record) => Some((crate::classes::Toolset::Mep, record)),
            #[cfg(feature = "civil")]
            Self::Civil(record) => Some((crate::classes::Toolset::Civil, record)),
            #[cfg(feature = "mechanical")]
            Self::Mechanical(record) => Some((crate::classes::Toolset::Mechanical, record)),
            #[cfg(feature = "plant")]
            Self::Plant(record) => Some((crate::classes::Toolset::Plant, record)),
            #[cfg(feature = "map")]
            Self::Map(record) => Some((crate::classes::Toolset::Map, record)),
            #[cfg(feature = "raster")]
            Self::Raster(record) => Some((crate::classes::Toolset::Raster, record)),
            _ => None,
        }
    }

    /// The variant of `toolset` holding `record`; the record back when this
    /// build does not have the toolset's feature.
    #[expect(clippy::result_large_err, reason = "the error hands the record back by value; boxing it would change the signature of this public function")]
    pub fn from_toolset(
        toolset: crate::classes::Toolset,
        record: crate::classes::ToolsetObject,
    ) -> Result<Self, crate::classes::ToolsetObject> {
        #[cfg_attr(
            all(feature = "aec", feature = "arch", feature = "mep", feature = "civil", feature = "mechanical", feature = "plant", feature = "map", feature = "raster"),
            expect(unreachable_patterns, reason = "with every toolset feature on, each toolset has its arm")
        )]
        match toolset {
            #[cfg(feature = "aec")]
            crate::classes::Toolset::Aec => Ok(Self::Aec(record)),
            #[cfg(feature = "arch")]
            crate::classes::Toolset::Arch => Ok(Self::Arch(record)),
            #[cfg(feature = "mep")]
            crate::classes::Toolset::Mep => Ok(Self::Mep(record)),
            #[cfg(feature = "civil")]
            crate::classes::Toolset::Civil => Ok(Self::Civil(record)),
            #[cfg(feature = "mechanical")]
            crate::classes::Toolset::Mechanical => Ok(Self::Mechanical(record)),
            #[cfg(feature = "plant")]
            crate::classes::Toolset::Plant => Ok(Self::Plant(record)),
            #[cfg(feature = "map")]
            crate::classes::Toolset::Map => Ok(Self::Map(record)),
            #[cfg(feature = "raster")]
            crate::classes::Toolset::Raster => Ok(Self::Raster(record)),
            _ => Err(record),
        }
    }

    /// Drop opaque source bytes after changing an object's identity.
    pub(crate) fn clear_storage_data(&mut self) {
        match self {
            ObjectType::XRecord(value) => {
                value.raw_dwg_data = None;
                value.raw_dwg_version = None;
            }
            ObjectType::TableStyle(value) => value.raw_dxf_codes = None,
            ObjectType::SortEntitiesTable(value) => {
                value.raw_dxf_codes = None;
                value.raw_dxf_version = None;
            }
            ObjectType::ClassObject(value) => {
                if let ClassObjectData::CsacDocumentOptions(options) = &mut value.data {
                    options.raw_dwg_data = None;
                    options.raw_dwg_version = None;
                }
            }
            ObjectType::RegisteredClass(value) => {
                value.raw_dwg_data = None;
                value.raw_dwg_version = None;
            }
            ObjectType::Unknown {
                raw_dxf_codes,
                raw_dwg_data,
                raw_dwg_version,
                ..
            } => {
                *raw_dxf_codes = None;
                *raw_dwg_data = None;
                *raw_dwg_version = None;
            }
            ObjectType::Layout(value) => value.raw_plot_settings_codes = None,
            other => {
                if let Some((_, value)) = other.toolset_record_mut() {
                    value.raw_dwg_data = None;
                    value.raw_dwg_version = None;
                    value.raw_dxf_codes = None;
                }
            }
        }
    }
    /// Return the handle encoded in this object's payload.
    ///
    /// The document stores objects in a handle-indexed map, but decoded
    /// payloads also carry their intrinsic handle. This read-only accessor
    /// lets integrity checks compare the two identities without reaching into
    /// every object variant.
    pub fn intrinsic_handle(&self) -> Handle {
        match self {
            ObjectType::Dictionary(value) => value.handle,
            ObjectType::Layout(value) => value.handle,
            ObjectType::XRecord(value) => value.handle,
            ObjectType::Group(value) => value.handle,
            ObjectType::MLineStyle(value) => value.handle,
            ObjectType::ImageDefinition(value) => value.handle,
            ObjectType::UnderlayDefinition(value) => value.handle,
            ObjectType::PlotSettings(value) => value.handle,
            ObjectType::MultiLeaderStyle(value) => value.handle,
            ObjectType::TableStyle(value) => value.handle,
            ObjectType::TableContent(value) | ObjectType::TableTemplate(value) => value.common.handle,
            ObjectType::Scale(value) => value.handle,
            ObjectType::ObjectContextData(value) => value.handle,
            ObjectType::SortEntitiesTable(value) => value.handle,
            ObjectType::DictionaryVariable(value) => value.handle,
            ObjectType::VisualStyle(value) => value.handle,
            ObjectType::Material(value) => value.handle,
            ObjectType::ImageDefinitionReactor(value) => value.handle,
            ObjectType::GeoData(value) => value.handle,
            ObjectType::SpatialFilter(value) => value.handle,
            ObjectType::RasterVariables(value) => value.handle,
            ObjectType::BookColor(value) => value.handle,
            ObjectType::PlaceHolder(value) => value.handle,
            ObjectType::DictionaryWithDefault(value) => value.handle,
            ObjectType::WipeoutVariables(value) => value.handle,
            ObjectType::BlockVisibilityParameter(value) => value.handle,
            ObjectType::DynamicBlock(value) => value.handle,
            ObjectType::Associative(value) => value.handle,
            ObjectType::ClassObject(value) => value.handle,
            ObjectType::DataObject(value) => value.handle,
            ObjectType::Field(value) => value.handle,
            ObjectType::FieldList(value) => value.handle,
            ObjectType::RegisteredClass(value) => value.handle,
            ObjectType::DgnLineStyle(value) => value.handle,
            ObjectType::ProxyObject(value) => value.handle,
            #[cfg(feature = "aec")]
            ObjectType::Aec(value) => value.handle,
            #[cfg(feature = "arch")]
            ObjectType::Arch(value) => value.handle,
            #[cfg(feature = "mep")]
            ObjectType::Mep(value) => value.handle,
            #[cfg(feature = "civil")]
            ObjectType::Civil(value) => value.handle,
            #[cfg(feature = "mechanical")]
            ObjectType::Mechanical(value) => value.handle,
            #[cfg(feature = "plant")]
            ObjectType::Plant(value) => value.handle,
            #[cfg(feature = "map")]
            ObjectType::Map(value) => value.handle,
            #[cfg(feature = "raster")]
            ObjectType::Raster(value) => value.handle,
            ObjectType::Unknown { handle, .. } => *handle,
        }
    }

    /// Restore storage-only data omitted from serde after editing an object's
    /// public representation. Serialized associative `source_version` keeps
    /// its edited value, including `None`. The source and destination must have
    /// the same variant and identity; callers remain responsible for that check.
    pub fn preserve_storage_data_from(&mut self, source: &Self) {
        match (self, source) {
            (Self::Layout(value), Self::Layout(source)) => {
                value.raw_plot_settings_codes = source.raw_plot_settings_codes.clone();
            }
            (Self::XRecord(value), Self::XRecord(source)) => {
                value.raw_dwg_data = source.raw_dwg_data.clone();
                value.raw_dwg_version = source.raw_dwg_version;
            }
            (Self::TableStyle(value), Self::TableStyle(source)) => {
                value.raw_dxf_codes = source.raw_dxf_codes.clone();
            }
            (Self::SortEntitiesTable(value), Self::SortEntitiesTable(source)) => {
                value.raw_dxf_codes = source.raw_dxf_codes.clone();
                value.raw_dxf_version = source.raw_dxf_version;
            }
            (Self::ClassObject(value), Self::ClassObject(source)) => {
                if let (
                    ClassObjectData::CsacDocumentOptions(value),
                    ClassObjectData::CsacDocumentOptions(source),
                ) = (&mut value.data, &source.data)
                {
                    value.raw_dwg_data = source.raw_dwg_data.clone();
                    value.raw_dwg_version = source.raw_dwg_version;
                }
            }
            (Self::RegisteredClass(value), Self::RegisteredClass(source)) => {
                value.raw_dwg_data = source.raw_dwg_data.clone();
                value.raw_dwg_version = source.raw_dwg_version;
            }
            (
                Self::Unknown {
                    raw_dxf_codes,
                    raw_dwg_data,
                    raw_dwg_version,
                    ..
                },
                Self::Unknown {
                    raw_dxf_codes: source_dxf,
                    raw_dwg_data: source_dwg,
                    raw_dwg_version: source_version,
                    ..
                },
            ) => {
                *raw_dxf_codes = source_dxf.clone();
                *raw_dwg_data = source_dwg.clone();
                *raw_dwg_version = *source_version;
            }
            (value, source) => {
                if let (Some((toolset, value)), Some((source_toolset, source))) =
                    (value.toolset_record_mut(), source.toolset_record())
                {
                    if toolset == source_toolset {
                        value.raw_dwg_data = source.raw_dwg_data.clone();
                        value.raw_dwg_version = source.raw_dwg_version;
                        value.raw_dxf_codes = source.raw_dxf_codes.clone();
                    }
                }
            }
        }
    }

    /// Update the object's intrinsic handle when the document resolves a
    /// collision.  Keeping this exhaustive prevents newly-supported object
    /// classes from being written under a map key that disagrees with the
    /// handle encoded inside their record.
    pub(crate) fn set_handle(&mut self, handle: Handle) {
        match self {
            ObjectType::Dictionary(value) => value.handle = handle,
            ObjectType::Layout(value) => value.handle = handle,
            ObjectType::XRecord(value) => value.handle = handle,
            ObjectType::Group(value) => value.handle = handle,
            ObjectType::MLineStyle(value) => value.handle = handle,
            ObjectType::ImageDefinition(value) => value.handle = handle,
            ObjectType::UnderlayDefinition(value) => value.handle = handle,
            ObjectType::PlotSettings(value) => value.handle = handle,
            ObjectType::MultiLeaderStyle(value) => value.handle = handle,
            ObjectType::TableStyle(value) => value.handle = handle,
            ObjectType::TableContent(value) | ObjectType::TableTemplate(value) => {
                value.common.handle = handle
            }
            ObjectType::Scale(value) => value.handle = handle,
            ObjectType::ObjectContextData(value) => value.handle = handle,
            ObjectType::SortEntitiesTable(value) => value.handle = handle,
            ObjectType::DictionaryVariable(value) => value.handle = handle,
            ObjectType::VisualStyle(value) => value.handle = handle,
            ObjectType::Material(value) => value.handle = handle,
            ObjectType::ImageDefinitionReactor(value) => value.handle = handle,
            ObjectType::GeoData(value) => value.handle = handle,
            ObjectType::SpatialFilter(value) => value.handle = handle,
            ObjectType::RasterVariables(value) => value.handle = handle,
            ObjectType::BookColor(value) => value.handle = handle,
            ObjectType::PlaceHolder(value) => value.handle = handle,
            ObjectType::DictionaryWithDefault(value) => value.handle = handle,
            ObjectType::WipeoutVariables(value) => value.handle = handle,
            ObjectType::BlockVisibilityParameter(value) => value.handle = handle,
            ObjectType::DynamicBlock(value) => value.handle = handle,
            ObjectType::Associative(value) => value.handle = handle,
            ObjectType::ClassObject(value) => value.handle = handle,
            ObjectType::DataObject(value) => value.handle = handle,
            ObjectType::Field(value) => value.handle = handle,
            ObjectType::FieldList(value) => value.handle = handle,
            ObjectType::RegisteredClass(value) => value.handle = handle,
            ObjectType::DgnLineStyle(value) => value.handle = handle,
            ObjectType::ProxyObject(value) => value.handle = handle,
            #[cfg(feature = "aec")]
            ObjectType::Aec(value) => value.handle = handle,
            #[cfg(feature = "arch")]
            ObjectType::Arch(value) => value.handle = handle,
            #[cfg(feature = "mep")]
            ObjectType::Mep(value) => value.handle = handle,
            #[cfg(feature = "civil")]
            ObjectType::Civil(value) => value.handle = handle,
            #[cfg(feature = "mechanical")]
            ObjectType::Mechanical(value) => value.handle = handle,
            #[cfg(feature = "plant")]
            ObjectType::Plant(value) => value.handle = handle,
            #[cfg(feature = "map")]
            ObjectType::Map(value) => value.handle = handle,
            #[cfg(feature = "raster")]
            ObjectType::Raster(value) => value.handle = handle,
            ObjectType::Unknown {
                handle: old_handle, ..
            } => *old_handle = handle,
        }
    }

    /// Whether the object's intrinsic handle is NULL. Used by document
    /// resolution to find records that arrived without a handle.
    pub(crate) fn has_null_handle(&self) -> bool {
        match self {
            ObjectType::Dictionary(value) => value.handle.is_null(),
            ObjectType::Layout(value) => value.handle.is_null(),
            ObjectType::XRecord(value) => value.handle.is_null(),
            ObjectType::Group(value) => value.handle.is_null(),
            ObjectType::MLineStyle(value) => value.handle.is_null(),
            ObjectType::ImageDefinition(value) => value.handle.is_null(),
            ObjectType::UnderlayDefinition(value) => value.handle.is_null(),
            ObjectType::PlotSettings(value) => value.handle.is_null(),
            ObjectType::MultiLeaderStyle(value) => value.handle.is_null(),
            ObjectType::TableStyle(value) => value.handle.is_null(),
            ObjectType::TableContent(value) | ObjectType::TableTemplate(value) => {
                value.common.handle.is_null()
            }
            ObjectType::Scale(value) => value.handle.is_null(),
            ObjectType::ObjectContextData(value) => value.handle.is_null(),
            ObjectType::SortEntitiesTable(value) => value.handle.is_null(),
            ObjectType::DictionaryVariable(value) => value.handle.is_null(),
            ObjectType::VisualStyle(value) => value.handle.is_null(),
            ObjectType::Material(value) => value.handle.is_null(),
            ObjectType::ImageDefinitionReactor(value) => value.handle.is_null(),
            ObjectType::GeoData(value) => value.handle.is_null(),
            ObjectType::SpatialFilter(value) => value.handle.is_null(),
            ObjectType::RasterVariables(value) => value.handle.is_null(),
            ObjectType::BookColor(value) => value.handle.is_null(),
            ObjectType::PlaceHolder(value) => value.handle.is_null(),
            ObjectType::DictionaryWithDefault(value) => value.handle.is_null(),
            ObjectType::WipeoutVariables(value) => value.handle.is_null(),
            ObjectType::BlockVisibilityParameter(value) => value.handle.is_null(),
            ObjectType::DynamicBlock(value) => value.handle.is_null(),
            ObjectType::Associative(value) => value.handle.is_null(),
            ObjectType::ClassObject(value) => value.handle.is_null(),
            ObjectType::DataObject(value) => value.handle.is_null(),
            ObjectType::Field(value) => value.handle.is_null(),
            ObjectType::FieldList(value) => value.handle.is_null(),
            ObjectType::RegisteredClass(value) => value.handle.is_null(),
            ObjectType::DgnLineStyle(value) => value.handle.is_null(),
            ObjectType::ProxyObject(value) => value.handle.is_null(),
            #[cfg(feature = "aec")]
            ObjectType::Aec(value) => value.handle.is_null(),
            #[cfg(feature = "arch")]
            ObjectType::Arch(value) => value.handle.is_null(),
            #[cfg(feature = "mep")]
            ObjectType::Mep(value) => value.handle.is_null(),
            #[cfg(feature = "civil")]
            ObjectType::Civil(value) => value.handle.is_null(),
            #[cfg(feature = "mechanical")]
            ObjectType::Mechanical(value) => value.handle.is_null(),
            #[cfg(feature = "plant")]
            ObjectType::Plant(value) => value.handle.is_null(),
            #[cfg(feature = "map")]
            ObjectType::Map(value) => value.handle.is_null(),
            #[cfg(feature = "raster")]
            ObjectType::Raster(value) => value.handle.is_null(),
            ObjectType::Unknown { handle, .. } => handle.is_null(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dictionary_creation() {
        let mut dict = Dictionary::new();
        assert!(dict.is_empty());

        dict.add_entry("KEY1", Handle::new(100));
        assert_eq!(dict.len(), 1);
        assert_eq!(dict.get("KEY1"), Some(Handle::new(100)));
        assert_eq!(dict.get("KEY2"), None);
    }

    #[test]
    fn test_dictionary_collection_operations() {
        let mut dict = Dictionary::new();
        assert!(dict.is_empty());
        assert_eq!(dict.len(), 0);

        // insert and case-insensitivity
        assert_eq!(dict.insert("Alpha", Handle::new(10)), None);
        assert!(dict.contains_key("alpha"));
        assert!(dict.contains_key("ALPHA"));
        assert_eq!(dict.get("ALPHA"), Some(Handle::new(10)));
        assert_eq!(dict.len(), 1);

        // replacement
        assert_eq!(dict.insert("ALPHA", Handle::new(20)), Some(Handle::new(10)));
        assert_eq!(dict.len(), 1);
        assert_eq!(dict.get("alpha"), Some(Handle::new(20)));

        // set alias
        assert_eq!(dict.set("Beta", Handle::new(30)), None);
        assert_eq!(dict.len(), 2);

        // hard-owner synchronization on removal
        dict.set_entry_hard_owner("Alpha", true);
        assert!(dict.is_entry_hard_owner("ALPHA"));

        // remove
        assert_eq!(dict.remove("alpha"), Some(Handle::new(20)));
        assert!(!dict.contains_key("alpha"));
        assert!(!dict.is_entry_hard_owner("alpha"));
        assert_eq!(dict.len(), 1);

        // remove_entry
        assert_eq!(dict.remove_entry("NonExistent"), None);
        assert_eq!(dict.remove_entry("BETA"), Some(("Beta".to_string(), Handle::new(30))));
        assert!(dict.is_empty());

        // iterators and clear
        dict.insert("One", Handle::new(1));
        dict.insert("Two", Handle::new(2));
        let keys: Vec<&str> = dict.keys().collect();
        assert_eq!(keys, vec!["One", "Two"]);
        let values: Vec<Handle> = dict.values().collect();
        assert_eq!(values, vec![Handle::new(1), Handle::new(2)]);
        let pairs: Vec<(&str, Handle)> = dict.iter().collect();
        assert_eq!(pairs, vec![("One", Handle::new(1)), ("Two", Handle::new(2))]);

        dict.clear();
        assert!(dict.is_empty());
        assert_eq!(dict.len(), 0);
    }

    #[test]
    fn test_layout_creation() {
        let layout = Layout::new("Layout1");
        assert_eq!(layout.name, "Layout1");
        assert_eq!(layout.tab_order, 0);
    }

    #[test]
    fn public_record_edit_can_preserve_opaque_object_data() {
        let source = ObjectType::Unknown {
            type_name: "CUSTOM_OBJECT".into(),
            handle: Handle::new(0x42),
            owner: Handle::NULL,
            raw_dxf_codes: Some(vec![(1, "source".into())]),
            raw_dwg_data: Some(vec![1, 2, 3]),
            raw_dwg_handle_bits: 7,
            raw_dwg_version: Some(crate::types::DxfVersion::AC1032),
        };
        let mut edited = ObjectType::Unknown {
            type_name: "EDITED_OBJECT".into(),
            handle: Handle::new(0x42),
            owner: Handle::NULL,
            raw_dxf_codes: None,
            raw_dwg_data: None,
            raw_dwg_handle_bits: 7,
            raw_dwg_version: None,
        };

        edited.preserve_storage_data_from(&source);

        let ObjectType::Unknown {
            type_name,
            raw_dxf_codes,
            raw_dwg_data,
            raw_dwg_version,
            ..
        } = edited
        else {
            panic!("expected ObjectType::Unknown")
        };
        assert_eq!(type_name, "EDITED_OBJECT");
        assert_eq!(raw_dxf_codes, Some(vec![(1, "source".into())]));
        assert_eq!(raw_dwg_data, Some(vec![1, 2, 3]));
        assert_eq!(raw_dwg_version, Some(crate::types::DxfVersion::AC1032));
    }
}

#[cfg(test)]
mod size_tests {
    /// Every object in `CadDocument::objects` takes a slot this large, so
    /// payloads above a couple of hundred bytes live behind a `Box`.
    #[test]
    fn object_type_stays_small() {
        let size = size_of::<super::ObjectType>();
        println!("ObjectType = {size} bytes");
        assert!(size <= 256, "ObjectType grew to {size} bytes");
    }
}
