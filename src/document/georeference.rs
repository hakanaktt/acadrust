//! A drawing's georeference: the GEODATA object of its model space.
//!
//! AutoCAD keeps the georeference of a drawing (GEOGRAPHICLOCATION) in one
//! GEODATA object, linked into the owner graph like this:
//!
//! - the model space block record's extension dictionary names it under the
//!   key `ACAD_GEOGRAPHICDATA`;
//! - the GEODATA is owned by that dictionary, lists it as its only reactor,
//!   and points back at the model space block record as its host block.
//!
//! An unowned GEODATA, or one hosted by another block, does not declare the
//! drawing's coordinate system. A dictionary entry whose object no longer
//! exists (a deleted GEODATA whose entry stayed behind) is skipped.
//!
//! The coordinate system itself is stored as a MapGuide coordinate-system
//! definition (XML) in [`GeoData::coordinate_system_definition`].
//! [`GeoCoordinateSystem`] writes the short form of that definition that
//! names the system by its EPSG code; acadrust has no EPSG database, so the
//! caller gives the code, name, unit and axes.

use super::CadDocument;
use crate::objects::{GeoData, ObjectType};
use crate::types::{Handle, Vector2, Vector3};

/// The key under which model space's extension dictionary names its GEODATA.
pub const GEODATA_DICTIONARY_KEY: &str = "ACAD_GEOGRAPHICDATA";

/// The direction of an axis of a coordinate system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GeoAxis {
    East,
    West,
    North,
    South,
}

impl GeoAxis {
    /// The axis name in the definition (`Easting`, ...).
    fn name(self) -> &'static str {
        match self {
            GeoAxis::East => "Easting",
            GeoAxis::West => "Westing",
            GeoAxis::North => "Northing",
            GeoAxis::South => "Southing",
        }
    }

    /// The axis abbreviation in the definition (`E`, ...).
    fn abbreviation(self) -> &'static str {
        match self {
            GeoAxis::East => "E",
            GeoAxis::West => "W",
            GeoAxis::North => "N",
            GeoAxis::South => "S",
        }
    }

    /// The axis direction in the definition (`East`, ...).
    fn direction(self) -> &'static str {
        match self {
            GeoAxis::East => "East",
            GeoAxis::West => "West",
            GeoAxis::North => "North",
            GeoAxis::South => "South",
        }
    }
}

/// Whether a coordinate system is projected or geographic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GeoCoordinateSystemKind {
    /// A projected grid ([`GeoData::coordinate_type`] 2).
    Projected,
    /// Latitude and longitude ([`GeoData::coordinate_type`] 3).
    Geographic,
}

/// A coordinate system named by its EPSG code, as a drawing's GEODATA
/// stores it.
///
/// ```
/// use acadrust::{GeoAxis, GeoCoordinateSystem};
///
/// let crs = GeoCoordinateSystem::projected(
///     5514,
///     "S-JTSK / Krovak East North",
///     "m",
///     [GeoAxis::East, GeoAxis::North],
/// );
/// assert!(crs.definition().contains("<Alias id=\"5514\" type=\"CoordinateSystem\">"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoCoordinateSystem {
    /// The EPSG code.
    pub epsg: u32,
    /// The system's name (`S-JTSK / Krovak East North`).
    pub name: String,
    /// Projected or geographic.
    pub kind: GeoCoordinateSystemKind,
    /// The unit of the axes as the definition names it (`m`, `ft`, `degree`).
    pub unit: String,
    /// The first and second axis, in their order.
    pub axes: [GeoAxis; 2],
    /// The system as WKT, stored in [`GeoData::coordinate_system_wkt`]; none
    /// leaves that field empty.
    pub wkt: Option<String>,
}

impl GeoCoordinateSystem {
    /// A projected coordinate system.
    pub fn projected(
        epsg: u32,
        name: impl Into<String>,
        unit: impl Into<String>,
        axes: [GeoAxis; 2],
    ) -> Self {
        Self::new(epsg, name, GeoCoordinateSystemKind::Projected, unit, axes)
    }

    /// A geographic coordinate system.
    pub fn geographic(
        epsg: u32,
        name: impl Into<String>,
        unit: impl Into<String>,
        axes: [GeoAxis; 2],
    ) -> Self {
        Self::new(epsg, name, GeoCoordinateSystemKind::Geographic, unit, axes)
    }

    fn new(
        epsg: u32,
        name: impl Into<String>,
        kind: GeoCoordinateSystemKind,
        unit: impl Into<String>,
        axes: [GeoAxis; 2],
    ) -> Self {
        Self {
            epsg,
            name: name.into(),
            kind,
            unit: unit.into(),
            axes,
            wkt: None,
        }
    }

    /// The same system with its WKT.
    pub fn with_wkt(mut self, wkt: impl Into<String>) -> Self {
        self.wkt = Some(wkt.into());
        self
    }

    /// [`GeoData::coordinate_type`] of the system: 2 projected, 3 geographic.
    pub fn coordinate_type(&self) -> i16 {
        match self.kind {
            GeoCoordinateSystemKind::Projected => 2,
            GeoCoordinateSystemKind::Geographic => 3,
        }
    }

    /// The MapGuide coordinate-system definition of the system: its name,
    /// unit and two axes, and an alias that names it by its EPSG code. Lines
    /// end in `\n`, the last one without; the name and unit are XML-escaped.
    pub fn definition(&self) -> String {
        let element = match self.kind {
            GeoCoordinateSystemKind::Projected => "ProjectedCoordinateSystem",
            GeoCoordinateSystemKind::Geographic => "GeographicCoordinateSystem",
        };
        let code = self.epsg;
        let mut lines = vec![
            r#"<?xml version="1.0" encoding="UTF-16" standalone="no" ?>"#.to_string(),
            r#"<Dictionary version="1.0" xmlns="http://www.osgeo.org/mapguide/coordinatesystem">"#
                .to_string(),
            format!(r#"<{element} id="EPSG:{code}">"#),
            format!("<Name>{}</Name>", xml_escape(&self.name)),
            format!(r#"<Axis uom="{}">"#, xml_escape(&self.unit)),
        ];
        for (order, axis) in self.axes.iter().enumerate() {
            lines.extend([
                "<CoordinateSystemAxis>".to_string(),
                format!("<AxisOrder>{}</AxisOrder>", order + 1),
                format!("<AxisName>{}</AxisName>", axis.name()),
                format!(
                    "<AxisAbbreviation>{}</AxisAbbreviation>",
                    axis.abbreviation()
                ),
                format!("<AxisDirection>{}</AxisDirection>", axis.direction()),
                "</CoordinateSystemAxis>".to_string(),
            ]);
        }
        lines.extend([
            "</Axis>".to_string(),
            format!("</{element}>"),
            format!(r#"<Alias id="{code}" type="CoordinateSystem">"#),
            format!("<ObjectId>EPSG:{code}</ObjectId>"),
            "<Namespace>EPSG Code</Namespace>".to_string(),
            "</Alias>".to_string(),
            "</Dictionary>".to_string(),
        ]);
        lines.join("\n")
    }

    /// Puts the system into `geodata`: its coordinate type, definition and
    /// WKT (emptied when the system has none). Nothing else changes, so a
    /// georeference keeps its points, directions and units.
    pub fn apply_to(&self, geodata: &mut GeoData) {
        geodata.coordinate_type = self.coordinate_type();
        geodata.coordinate_system_definition = self.definition();
        geodata.coordinate_system_wkt = self.wkt.clone().unwrap_or_default();
    }
}

/// `&`, `<`, `>` and `"` as XML entities.
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Metres per drawing unit of an `$INSUNITS` code; `None` for 0 (unitless)
/// and unknown codes.
fn insunits_metres(code: i16) -> Option<f64> {
    Some(match code {
        1 => 0.0254,
        2 => 0.3048,
        3 => 1609.344,
        4 => 0.001,
        5 => 0.01,
        6 => 1.0,
        7 => 1000.0,
        8 => 2.54e-8,
        9 => 2.54e-5,
        10 => 0.9144,
        11 => 1e-10,
        12 => 1e-9,
        13 => 1e-6,
        14 => 0.1,
        15 => 10.0,
        16 => 100.0,
        17 => 1e9,
        18 => 1.495_978_707e11,
        19 => 9.460_730_472_580_8e15,
        20 => 3.085_677_581_491_367e16,
        21 => 1200.0 / 3937.0,
        22 => 100.0 / 3937.0,
        23 => 3600.0 / 3937.0,
        24 => 6_336_000.0 / 3937.0,
        _ => return None,
    })
}

impl GeoData {
    /// A new georeference in `crs`: the drawing point `design_point` lies at
    /// `reference_point` of the system.
    ///
    /// North is the drawing's +Y and up its +Z. The horizontal and vertical
    /// units are the drawing's `insertion_units` (`$INSUNITS`,
    /// [`HeaderVariables::insertion_units`](crate::document::HeaderVariables::insertion_units)),
    /// each with its size in metres as unit scale; a unitless or unknown code
    /// gives unit 0 and scale 1. Scale estimation is 1 (none) with a user
    /// scale factor of 1, and the object version is 3 (R2013 and later).
    /// [`CadDocument::set_model_space_geodata`] links it into a drawing.
    pub fn georeference(
        crs: &GeoCoordinateSystem,
        insertion_units: i16,
        design_point: Vector3,
        reference_point: Vector3,
    ) -> Self {
        let (units, scale) = match insunits_metres(insertion_units) {
            Some(metres) => (i32::from(insertion_units), metres),
            None => (0, 1.0),
        };
        let mut geodata = GeoData {
            version: 3,
            design_point,
            reference_point,
            north_direction: Vector2::new(0.0, 1.0),
            up_direction: Vector3::new(0.0, 0.0, 1.0),
            horizontal_unit_scale: scale,
            vertical_unit_scale: scale,
            horizontal_units: units,
            vertical_units: units,
            scale_estimation_method: 1,
            user_scale_factor: 1.0,
            ..GeoData::new()
        };
        crs.apply_to(&mut geodata);
        geodata
    }
}

impl CadDocument {
    /// The handle of the drawing's georeference: the first GEODATA that model
    /// space's extension dictionary names under [`GEODATA_DICTIONARY_KEY`]. An
    /// entry whose object is missing or no GEODATA is skipped.
    pub fn model_space_geodata_handle(&self) -> Option<Handle> {
        let model_space = self.block_records.get("*Model_Space")?.handle;
        let dictionary = self.extension_dictionary_handle(model_space)?;
        let Some(ObjectType::Dictionary(dictionary)) = self.objects.get(&dictionary) else {
            return None;
        };
        dictionary
            .entries
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case(GEODATA_DICTIONARY_KEY))
            .map(|(_, handle)| *handle)
            .find(|handle| matches!(self.objects.get(handle), Some(ObjectType::GeoData(_))))
    }

    /// The drawing's georeference (see [`Self::model_space_geodata_handle`]).
    pub fn model_space_geodata(&self) -> Option<&GeoData> {
        match self.objects.get(&self.model_space_geodata_handle()?)? {
            ObjectType::GeoData(geodata) => Some(geodata),
            _ => None,
        }
    }

    /// Mutable counterpart of [`Self::model_space_geodata`], to change the
    /// georeference in place (for example its system, with
    /// [`GeoCoordinateSystem::apply_to`]).
    pub fn model_space_geodata_mut(&mut self) -> Option<&mut GeoData> {
        let handle = self.model_space_geodata_handle()?;
        match self.objects.get_mut(&handle)? {
            ObjectType::GeoData(geodata) => Some(geodata),
            _ => None,
        }
    }

    /// Sets the drawing's georeference to `geodata` and returns its handle;
    /// `None` when the document has no model space block record.
    ///
    /// The object is linked as AutoCAD links it: owned by model space's
    /// extension dictionary (made when missing), with that dictionary as its
    /// reactor and model space as its host block, and named by the dictionary
    /// under [`GEODATA_DICTIONARY_KEY`]. Those fields of `geodata` are
    /// overwritten; everything else, the object version included, is kept as
    /// given ([`GeoData::georeference`] makes a new one).
    ///
    /// An existing georeference is replaced under its own handle, keeping its
    /// extension dictionary when `geodata` names none; without one a handle is
    /// allocated. The dictionary is left with one entry under the key: an
    /// entry naming a missing object takes the new handle, and further such
    /// entries are removed.
    pub fn set_model_space_geodata(&mut self, mut geodata: GeoData) -> Option<Handle> {
        let model_space = self.block_records.get("*Model_Space")?.handle;
        let dictionary = self.ensure_extension_dictionary(model_space);
        let handle = match self.model_space_geodata_handle() {
            Some(handle) => {
                if let Some(ObjectType::GeoData(old)) = self.objects.get(&handle) {
                    if geodata.xdictionary_handle.is_none() {
                        geodata.xdictionary_handle = old.xdictionary_handle;
                    }
                }
                handle
            }
            None => self.allocate_handle(),
        };
        geodata.handle = handle;
        geodata.owner = dictionary;
        geodata.reactors = vec![dictionary];
        geodata.host_block = model_space;
        self.objects
            .insert(handle, ObjectType::GeoData(Box::new(geodata)));

        // The entries under the key that may name this object: its own and
        // those naming no GEODATA (stale). The first of them names it, the
        // rest go. No live GEODATA comes before them: the lookup above would
        // have found it.
        let replaceable: Vec<Handle> = match self.objects.get(&dictionary) {
            Some(ObjectType::Dictionary(entries)) => entries
                .entries
                .iter()
                .filter(|(key, _)| key.eq_ignore_ascii_case(GEODATA_DICTIONARY_KEY))
                .map(|(_, entry)| *entry)
                .filter(|entry| {
                    *entry == handle
                        || !matches!(self.objects.get(entry), Some(ObjectType::GeoData(_)))
                })
                .collect(),
            _ => Vec::new(),
        };
        if let Some(ObjectType::Dictionary(entries)) = self.objects.get_mut(&dictionary) {
            let mut placed = false;
            entries.entries.retain_mut(|(key, entry)| {
                if !key.eq_ignore_ascii_case(GEODATA_DICTIONARY_KEY) || !replaceable.contains(entry)
                {
                    return true;
                }
                if placed {
                    return false;
                }
                *entry = handle;
                placed = true;
                true
            });
            if !placed {
                entries.add_entry(GEODATA_DICTIONARY_KEY, handle);
            }
        }
        Some(handle)
    }
}
