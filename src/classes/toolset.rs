//! Classes registered by the vertical toolsets: AEC base platform,
//! architecture, building systems (MEP), civil, mechanical, plant, map and
//! raster.
//!
//! [`toolset_of`] names the toolset of a registered class from its CLASSES
//! entry. Each toolset has its own entity and object variant
//! ([`crate::entities::ExtendedEntityData`] and [`crate::objects::ObjectType`]),
//! behind a cargo feature of the same name. With the feature off, the records
//! of that toolset stay unknown entities and objects, saved back unchanged.
//!
//! [`ToolsetEntity`] and [`ToolsetObject`] keep the record as stored, with the
//! polylines and preview of its proxy graphics. The toolset modules read and
//! edit the class bodies.

use crate::entities::{ProxyGraphicRecord, ProxyGraphics};
use crate::types::{DxfVersion, Handle, Vector3};

/// A toolset that registers its own classes in a drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Toolset {
    Aec,
    Arch,
    Mep,
    Civil,
    Mechanical,
    Plant,
    Map,
    Raster,
}

impl Toolset {
    pub const ALL: [Toolset; 8] = [
        Toolset::Aec,
        Toolset::Arch,
        Toolset::Mep,
        Toolset::Civil,
        Toolset::Mechanical,
        Toolset::Plant,
        Toolset::Map,
        Toolset::Raster,
    ];

    /// Display name of the toolset.
    pub fn name(self) -> &'static str {
        match self {
            Toolset::Aec => "AEC",
            Toolset::Arch => "Arch",
            Toolset::Mep => "MEP",
            Toolset::Civil => "Civil",
            Toolset::Mechanical => "Mechanical",
            Toolset::Plant => "Plant",
            Toolset::Map => "Map",
            Toolset::Raster => "Raster",
        }
    }

    /// Whether this build reads the toolset's records into their own variant.
    pub fn enabled(self) -> bool {
        match self {
            Toolset::Aec => cfg!(feature = "aec"),
            Toolset::Arch => cfg!(feature = "arch"),
            Toolset::Mep => cfg!(feature = "mep"),
            Toolset::Civil => cfg!(feature = "civil"),
            Toolset::Mechanical => cfg!(feature = "mechanical"),
            Toolset::Plant => cfg!(feature = "plant"),
            Toolset::Map => cfg!(feature = "map"),
            Toolset::Raster => cfg!(feature = "raster"),
        }
    }
}

/// The toolset that registered a class, from its CLASSES entry.
///
/// The C++ class name decides first for unambiguous prefixes: the same DXF
/// name can belong to two toolsets (`AEC_DISP_REP_COL_BLOCK` is
/// `AeccuDbDispRepColBlock` in Civil and `AecbDbDispRepColBlock` in MEP).
/// `AecDb*` is shared by the AEC base platform and Architecture, so the
/// registering application decides between them before falling back to the
/// `AecDb*` class stem, and the DXF name decides only when the drawing gives
/// neither.
pub fn toolset_of(dxf_name: &str, cpp_class_name: &str, application_name: &str) -> Option<Toolset> {
    let cpp = cpp_class_name.trim();
    if let Some(toolset) = by_cpp(cpp) {
        return Some(toolset);
    }
    let application = application_name
        .trim_start_matches(['"', '\\', ' '])
        .split(['|', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    if let Some(toolset) = by_application(application) {
        return Some(toolset);
    }
    if cpp.starts_with("AecDb") {
        return Some(if is_arch_aec_db_cpp(cpp) {
            Toolset::Arch
        } else {
            Toolset::Aec
        });
    }
    if cpp.is_empty() && application.is_empty() {
        return by_dxf_name(dxf_name);
    }
    None
}

fn by_cpp(cpp: &str) -> Option<Toolset> {
    let upper_after = |prefix: &str| {
        cpp.strip_prefix(prefix)
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| c.is_ascii_uppercase())
    };
    if cpp.starts_with("Aecc") || cpp.starts_with("AecCv") {
        Some(Toolset::Civil)
    } else if cpp.starts_with("AecbDb") || cpp.starts_with("AbsToolsDb") {
        Some(Toolset::Mep)
    } else if cpp.starts_with("AeciDb") {
        Some(Toolset::Raster)
    } else if cpp.starts_with("AecsDb") || cpp.starts_with("AecDACHDb") {
        Some(Toolset::Arch)
    } else if cpp.starts_with("AcAec") {
        Some(Toolset::Aec)
    } else if upper_after("AcPp") {
        Some(Toolset::Plant)
    } else if upper_after("AcMap") || upper_after("CIrd") || upper_after("CAde") {
        Some(Toolset::Map)
    } else if upper_after("Acm")
        || upper_after("AcAm")
        || upper_after("Amdt")
        || upper_after("Amg")
    {
        Some(Toolset::Mechanical)
    } else {
        None
    }
}

fn is_arch_aec_db_cpp(cpp: &str) -> bool {
    let Some(rest) = cpp.strip_prefix("AecDb") else {
        return false;
    };
    let stem = rest
        .strip_prefix("DispRep")
        .or_else(|| rest.strip_prefix("DispProps"))
        .unwrap_or(rest);
    const ARCH_STEMS: &[&str] = &[
        "Wall",
        "Door",
        "Window",
        "Opening",
        "OpenFiller",
        "StdSizeOpening",
        "Endcap",
        "CleanupGroup",
        "Stair",
        "Railing",
        "Slab",
        "Roof",
        "Space",
        "Zone",
        "Area",
        "CurtainWall",
        "GridAssembly",
        "ColumnGrid",
        "CeilingGrid",
        "MassElem",
        "MassGroup",
        "2dSection",
        "BdgSection",
        "BdgElev",
        "Member",
        "VarsArchBase",
        "AnchorOpeningBaseToWall",
        "AnchorEntToWall",
        "RefEditStatusTracker",
    ];
    ARCH_STEMS.iter().any(|prefix| stem.starts_with(prefix))
}

/// Applications of the mechanical toolset and of the older desktop services
/// it carries (lower case, matched as prefixes).
const MECHANICAL_APPLICATIONS: &[&str] = &[
    "acmsymbb",
    "amdt",
    "amg",
    "acamg",
    "acadm",
    "acmechdwgviewmgmt",
    "designerassemblies",
    "designerservices",
    "mcadcomservices",
    "mapiam",
    "mapisurf",
    "mapiad",
    "amiservices",
    "acgrefservices",
    "acattribservices",
    "autosurf",
    "adgrefservices",
    "titleapp",
];

fn by_application(application: &str) -> Option<Toolset> {
    let lower = application.to_ascii_lowercase();
    if lower.is_empty() {
        None
    } else if lower.starts_with("aecc") || lower.starts_with("aeccivil") || lower.starts_with("lan_aecc") {
        Some(Toolset::Civil)
    } else if lower.starts_with("aecbase") {
        Some(Toolset::Aec)
    } else if lower.starts_with("aecb") {
        Some(Toolset::Mep)
    } else if lower.starts_with("aeci") {
        Some(Toolset::Raster)
    } else if lower.starts_with("aecarch")
        || lower.starts_with("aecstructure")
        || lower.starts_with("aecareacalc")
        || lower.starts_with("aecproject")
        || lower.starts_with("aecdcarch")
    {
        Some(Toolset::Arch)
    } else if lower.starts_with("aec") || lower.starts_with("lan_aec") {
        Some(Toolset::Aec)
    } else if lower.starts_with("acmap") || lower == "ird" || lower == "ade_arx" {
        Some(Toolset::Map)
    } else if lower.starts_with("acpp") {
        Some(Toolset::Plant)
    } else if MECHANICAL_APPLICATIONS.iter().any(|name| lower.starts_with(name)) {
        Some(Toolset::Mechanical)
    } else {
        None
    }
}

fn by_dxf_name(dxf_name: &str) -> Option<Toolset> {
    let upper = dxf_name.trim().to_ascii_uppercase();
    const ARCH_DXF_PREFIXES: &[&str] = &[
        "AECS_",
        "AEC_WALL",
        "AEC_DOOR",
        "AEC_WINDOW",
        "AEC_OPENING",
        "AEC_STAIR",
        "AEC_RAILING",
        "AEC_SLAB",
        "AEC_ROOF",
        "AEC_SPACE",
        "AEC_CURTAIN_WALL",
        "AEC_COLUMN_GRID",
        "AEC_CEILING_GRID",
        "AEC_MASS_",
        "AEC_2D_SECTION",
        "AEC_BDG_",
        "AEC_ZONE",
        "AEC_AREA",
        "AEC_ENDCAP",
        "AEC_FRAME_DEF",
        "AEC_CLEANUP_GROUP",
    ];
    if upper.starts_with("AECC_") {
        Some(Toolset::Civil)
    } else if upper.starts_with("AECB_") || upper.starts_with("ABST_") {
        Some(Toolset::Mep)
    } else if upper.starts_with("AECIDB") {
        Some(Toolset::Raster)
    } else if ARCH_DXF_PREFIXES.iter().any(|prefix| upper.starts_with(prefix)) {
        Some(Toolset::Arch)
    } else if upper.starts_with("AEC") || upper.starts_with("AAEC") {
        Some(Toolset::Aec)
    } else if upper.starts_with("ACPP") {
        Some(Toolset::Plant)
    } else {
        None
    }
}

/// A toolset entity record: the class identity, the body as stored, and the
/// polylines and preview of its proxy graphics.
///
/// The common entity fields (layer, color, handle) stay on the owning
/// [`crate::entities::ExtendedEntity`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ToolsetEntity {
    pub dxf_name: String,
    pub cpp_class_name: String,
    /// Closed or open profiles in world coordinates, from the proxy-graphics
    /// preview.
    pub profiles: Vec<Vec<Vector3>>,
    pub dwg_type_code: i16,
    pub dwg_handle_bits: i64,
    pub dwg_source_version: Option<DxfVersion>,
    pub raw_dwg_data: Option<Vec<u8>>,
    pub raw_dxf_codes: Option<Vec<(i32, String)>>,
    /// Numbers a toolset reader named in [`Self::raw_dwg_data`].
    pub fields: Vec<StoredNumber>,
    /// Preview records from the proxy-graphics blob.
    pub preview: Vec<PreviewRecord>,
}

impl ToolsetEntity {
    pub fn from_parts(
        dxf_name: impl Into<String>,
        cpp_class_name: impl Into<String>,
        graphic_data: Option<&[u8]>,
    ) -> Self {
        let dxf_name = dxf_name.into();
        let cpp_class_name: String = cpp_class_name.into();
        #[cfg(feature = "arch")]
        let cpp_class_name = if cpp_class_name.is_empty() {
            crate::classes::aec::arch::cpp_class_name(&dxf_name).unwrap_or("").to_string()
        } else {
            cpp_class_name
        };
        Self {
            profiles: decode_profiles(graphic_data),
            dxf_name,
            cpp_class_name,
            dwg_type_code: 0,
            dwg_handle_bits: 0,
            dwg_source_version: None,
            raw_dwg_data: None,
            raw_dxf_codes: None,
            fields: Vec::new(),
            preview: decode_preview(graphic_data),
        }
    }

    /// The toolset of this record's class.
    pub fn toolset(&self) -> Option<Toolset> {
        toolset_of(&self.dxf_name, &self.cpp_class_name, "")
    }
}

/// A non-graphical toolset object (style, display representation, anchor,
/// dictionary, standard) with its body as stored.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ToolsetObject {
    pub handle: Handle,
    pub owner: Handle,
    pub reactors: Vec<Handle>,
    pub xdictionary_handle: Option<Handle>,
    pub dxf_name: String,
    pub cpp_class_name: String,
    pub raw_dxf_codes: Option<Vec<(i32, String)>>,
    pub raw_dwg_data: Option<Vec<u8>>,
    pub raw_dwg_handle_bits: i64,
    pub raw_dwg_version: Option<DxfVersion>,
}

impl ToolsetObject {
    pub fn new(dxf_name: impl Into<String>, handle: Handle, owner: Handle) -> Self {
        let dxf_name = dxf_name.into();
        #[cfg(feature = "arch")]
        let cpp_class_name = crate::classes::aec::arch::cpp_class_name(&dxf_name)
            .unwrap_or("")
            .to_string();
        #[cfg(not(feature = "arch"))]
        let cpp_class_name = String::new();
        Self {
            handle,
            owner,
            reactors: Vec::new(),
            xdictionary_handle: None,
            dxf_name,
            cpp_class_name,
            raw_dxf_codes: None,
            raw_dwg_data: None,
            raw_dwg_handle_bits: 0,
            raw_dwg_version: None,
        }
    }

    /// The toolset of this object's class.
    pub fn toolset(&self) -> Option<Toolset> {
        toolset_of(&self.dxf_name, &self.cpp_class_name, "")
    }
}

/// One number found in the class bytes, with the role it plays for this entity.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StoredNumber {
    pub bit: i64,
    pub value: f64,
    pub role: NumberRole,
}

/// What a stored number means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum NumberRole {
    ProfileX,
    ProfileY,
    /// Reserved for compatibility; no semantic marker layout has been decoded.
    Marker,
    Width,
    Height,
    Length,
    /// Beam or column cross-section size.
    Section,
    Other,
}

/// One piece of the proxy-graphics preview.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PreviewRecord {
    Polyline(Vec<Vector3>),
    Text(String),
    FillOff,
    Other(u32),
}

pub(crate) fn decode_preview(graphic_data: Option<&[u8]>) -> Vec<PreviewRecord> {
    let Some(graphics) = graphic_data.and_then(ProxyGraphics::decode) else {
        return Vec::new();
    };
    graphics
        .records
        .into_iter()
        .map(|record| match record {
            ProxyGraphicRecord::FillOff => PreviewRecord::FillOff,
            ProxyGraphicRecord::UnicodeText(text) => PreviewRecord::Text(text.text),
            ProxyGraphicRecord::Unknown { record_type, data } => {
                if record_type == 6 {
                    polyline_from_type6(&data)
                        .map(PreviewRecord::Polyline)
                        .unwrap_or(PreviewRecord::Other(record_type))
                } else {
                    PreviewRecord::Other(record_type)
                }
            }
        })
        .collect()
}

const POINT_BYTES: usize = 24;
const MAX_POINTS: usize = 100_000;

/// Decode a type-6 profile payload: `u32` count, then `count` XYZ doubles.
pub fn polyline_from_type6(data: &[u8]) -> Option<Vec<Vector3>> {
    let count = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
    if !(2..=MAX_POINTS).contains(&count) {
        return None;
    }
    let needed = 4usize.checked_add(count.checked_mul(POINT_BYTES)?)?;
    if needed > data.len() {
        return None;
    }
    (0..count)
        .map(|index| {
            let offset = 4 + index * POINT_BYTES;
            let point = Vector3::new(
                read_f64(data, offset)?,
                read_f64(data, offset + 8)?,
                read_f64(data, offset + 16)?,
            );
            point_is_finite(point).then_some(point)
        })
        .collect()
}

/// Profiles carried by an entity's proxy-graphics blob.
pub fn decode_profiles(graphic_data: Option<&[u8]>) -> Vec<Vec<Vector3>> {
    let Some(graphics) = graphic_data.and_then(ProxyGraphics::decode) else {
        return Vec::new();
    };
    graphics
        .records
        .into_iter()
        .filter_map(|record| match record {
            ProxyGraphicRecord::Unknown {
                record_type: 6,
                data,
            } => polyline_from_type6(&data),
            _ => None,
        })
        .collect()
}

fn read_f64(data: &[u8], offset: usize) -> Option<f64> {
    let value = f64::from_le_bytes(data.get(offset..offset + 8)?.try_into().ok()?);
    value.is_finite().then_some(value)
}

pub(crate) fn point_is_finite(point: Vector3) -> bool {
    point.x.is_finite() && point.y.is_finite() && point.z.is_finite()
}

/// A merged reader over an entity record's class body, after its common
/// entity data.
#[cfg(any(feature = "aec", feature = "raster"))]
pub(crate) fn open_entity(
    data: &ToolsetEntity,
) -> crate::error::Result<crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader> {
    open_entity_encoded(data, encoding_rs::WINDOWS_1252.into())
}

/// [`open_entity`] with the encoding that texts before AC1021 are in.
#[cfg(any(feature = "_records", feature = "raster"))]
pub(crate) fn open_entity_encoded(
    data: &ToolsetEntity,
    encoding: crate::io::dxf::code_page::LegacyEncoding,
) -> crate::error::Result<crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader> {
    let raw = data.raw_dwg_data.as_deref().ok_or_else(|| {
        crate::error::DxfError::Parse("toolset entity has no DWG body".into())
    })?;
    let version = data.dwg_source_version.unwrap_or(DxfVersion::AC1032);
    let objects = crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader::with_encoding(
        Vec::new(),
        version,
        Default::default(),
        encoding,
    )?;
    let (type_code, mut reader) = objects.read_raw_record(raw, data.dwg_handle_bits)?;
    let common = objects.read_common_entity_data(&mut reader, type_code);
    reader.set_ref_handle(common.common.handle);
    reader.check_error()?;
    Ok(reader)
}

/// A merged reader over a dictionary object record's class body, after its
/// common object data.
#[cfg(any(feature = "aec", feature = "raster"))]
pub(crate) fn open_object(
    object: &ToolsetObject,
) -> crate::error::Result<crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader> {
    open_object_encoded(object, encoding_rs::WINDOWS_1252.into())
}

/// [`open_object`] with the encoding that texts before AC1021 are in.
#[cfg(any(feature = "_records", feature = "raster"))]
pub(crate) fn open_object_encoded(
    object: &ToolsetObject,
    encoding: crate::io::dxf::code_page::LegacyEncoding,
) -> crate::error::Result<crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader> {
    let raw = object.raw_dwg_data.as_deref().ok_or_else(|| {
        crate::error::DxfError::Parse("toolset object has no DWG body".into())
    })?;
    let version = object.raw_dwg_version.unwrap_or(DxfVersion::AC1032);
    let objects = crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader::with_encoding(
        Vec::new(),
        version,
        Default::default(),
        encoding,
    )?;
    let (type_code, mut reader) = objects.read_raw_record(raw, object.raw_dwg_handle_bits)?;
    reader.set_ref_handle(object.handle.value());
    objects.read_common_non_entity_data(&mut reader, type_code);
    reader.check_error()?;
    Ok(reader)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_go_to_their_toolset() {
        let cases = [
            ("AEC_WALL", "AecDbWall", "AecArchBase60", Some(Toolset::Arch)),
            ("AECS_MEMBER", "AecsDbMember", "AecStructureBase60", Some(Toolset::Arch)),
            ("BINRECORD", "AcAecBinRecord", "AecBase60", Some(Toolset::Aec)),
            ("AEC_MVBLOCK_REF", "AecDbMvBlockRef", "AecBase80", Some(Toolset::Aec)),
            ("AEC_PROPERTY_SET_DEF", "AecDbPropertySetDef", "AecSchedule", Some(Toolset::Aec)),
            ("AEC_MATERIAL_DEF", "AecDbMaterialDef", "AecBase80", Some(Toolset::Aec)),
            ("AEC_LIST_DEF", "AecDbListDefinition", "", Some(Toolset::Aec)),
            ("AEC_WALL", "AecDbWall", "", Some(Toolset::Arch)),
            ("AEC_DISP_REP_COL_BLOCK", "AeccuDbDispRepColBlock", "AeccParamPart100", Some(Toolset::Civil)),
            ("AEC_DISP_REP_COL_BLOCK", "AecbDbDispRepColBlock", "AecbCol", Some(Toolset::Mep)),
            ("AECC_ALIGNMENT", "AeccDbAlignment", "AeccLand130|Product Desc", Some(Toolset::Civil)),
            ("AEC_CVSECTIONVIEW", "AecCvViewSection", "AecCivilBase", Some(Toolset::Civil)),
            ("AECC_ALIGNMENT_LABEL_SET_EXT", "LabelGroupsInLabelSetExtensionObject", "AeccLand", Some(Toolset::Civil)),
            ("AECB_DUCT", "AecbDbDuct", "AecbHvacBase", Some(Toolset::Mep)),
            ("ABST_DISP_PROPS_CABLETRAY", "AbsToolsDbDispPropsCableTray", "AecbTools", Some(Toolset::Mep)),
            ("AECIDBEMBEDDEDRASTERIMAGE", "AeciDbEmbeddedRasterImage", "AECIIB", Some(Toolset::Raster)),
            ("ACPPPIPE", "AcPpDb3dPipe", "", Some(Toolset::Plant)),
            ("DMMAP", "AcMapDMMap", "AcMapDisplayManagement", Some(Toolset::Map)),
            ("IDX_HDR_DXF_NAME", "CAdeIndexHeader", "ADE_ARX", Some(Toolset::Map)),
            ("ACMSTANDARDISO", "AcmStandardISO", "\"AcmSymBB", Some(Toolset::Mechanical)),
            ("AM_DRAWING_MGR", "AcDmDwgMgr", "AcMechDwgViewMgmt", Some(Toolset::Mechanical)),
            ("ADAPPL", "AcAdAppl", "DesignerServices", Some(Toolset::Mechanical)),
            ("ACMESCOPE", "AcMeScope", "AcMeServices", None),
            ("ACDBPLACEHOLDER", "AcDbPlaceHolder", "ObjectDBX Classes", None),
            ("BDMOBJECT", "BdmDbObject", "BdmModule", None),
            ("AECC_SURFACE", "", "", Some(Toolset::Civil)),
            ("AEC_MVBLOCK_REF", "", "", Some(Toolset::Aec)),
            ("AEC_WALL", "", "", Some(Toolset::Arch)),
        ];
        for (dxf, cpp, app, expected) in cases {
            assert_eq!(toolset_of(dxf, cpp, app), expected, "{dxf} {cpp} {app}");
        }
    }
}
