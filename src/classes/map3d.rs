//! Map toolset objects: the names of their classes, and what the fields of
//! their records mean.
//!
//! [`display_maps`] gives the layers and groups of a drawing with the source,
//! the visibility and the colours of each. The other views are made from one
//! record, read with [`CadDocument::native_record`]: [`Resource`], [`Legend`],
//! [`LegendItem`], [`LegendTable`], [`LegendSymbol`], [`MapBook`], [`ScaleBar`]
//! and [`NorthArrow`]. A view is a copy for reading; to change a record, set
//! its fields and write it back with [`set_native_record`].
//!
//! The features of a layer are not in the drawing: its [`Resource`] says where
//! they are and how they look.
//!
//! [`set_native_record`]: super::record::set_native_record

use std::collections::HashMap;

use super::record::{AecRecord, AecValue};
use crate::types::{Color, Handle, Vector2, Vector3};
use crate::CadDocument;

/// DXF name, C++ class and registering application of each object class.
pub const OBJECT_CLASSES: &[(&str, &str, &str)] = &[
    ("DMMAPMANAGER", "AcMapDMMapManager", "AcMapDisplayManagement"),
    ("DMSTYLELIBRARY", "AcMapDMStyleLibrary", "AcMapDisplayManagement"),
    ("DMSTYLECATEGORY", "AcMapDMStyleCategory", "AcMapDisplayManagement"),
    ("DMMAP", "AcMapDMMap", "AcMapDisplayManagement"),
    ("DMGROUP", "AcMapDMGroup", "AcMapDisplayManagement"),
    ("DMBASEELEMENT", "AcMapDMBaseElement", "AcMapDisplayManagement"),
    ("DMLAYERELEMENT", "AcMapDMLayerElement", "AcMapDisplayManagement"),
    ("DMFASTDISPLAYELEMENT", "AcMapDMGisVectorElement", "AcMapDisplayManagement"),
    ("DMGISGRIDELEMENT", "AcMapDMGisGridElement", "AcMapDisplayManagement"),
    ("DMDEFAULTSTYLE", "AcMapDMDefaultStyle", "AcMapDisplayManagement"),
    ("DMSTYLEREFERENCE", "AcMapDMStyleReference", "AcMapDisplayManagement"),
    ("DMSURROGATESTYLESETS", "AcMapDMSurrogateStyleSets", "AcMapDisplayManagement"),
    ("DMSTYLIZEDENTITIESTABLE", "AcMapDMStylizedEntitiesTable", "AcMapDisplayManagement"),
    ("DMEESTYLIZEDDATACACHE", "AcMapDmEeStylizedDataCache", "AcMapDMUtils"),
    ("DMTHEMATICSTYLE", "AcMapDMThematicStyle", "AcMapDisplayManagement"),
    ("DMTHEMATICTABLE", "AcMapDMThematicTable", "AcMapDisplayManagement"),
    ("DMTHEMATICTABLEITEMCOLOR", "AcMapDMThematicTableItemColor", "AcMapDisplayManagement"),
    ("DMTHEMATICTABLEITEMDATAVALUE", "AcMapDMThematicTableItemDataValue", "AcMapDisplayManagement"),
    ("DMTHEMATICTABLEITEMLEGENDTEXT", "AcMapDMThematicTableItemLegendText", "AcMapDisplayManagement"),
    ("DMLEGEND", "AcMapDMLegend", "AcMapDisplayManagement"),
    ("LEGENDENTITY", "AcMapVectorLegendEntity", "AcMapDisplayManagement"),
    ("MAPGISLABELS", "AcMapLabels", "AcMapDisplayManagement"),
    ("MAPGISLAYERBITMAP", "AcMapGisLayerBitmap", "AcMapDisplayManagement"),
    ("MAPBULKFEATURE", "AcMapBulkFeature", "AcMapDisplayManagement"),
    ("MAPPOINTFEATURE", "AcMapPointFeature", "AcMapDisplayManagement"),
    ("MAPLINESTRING", "AcMapLineString", "AcMapDisplayManagement"),
    ("MAPPOLYLINEFEATURE", "AcMapPolylineFeature", "AcMapDisplayManagement"),
    ("MAPPOLYGON", "AcMapPolygon", "AcMapDisplayManagement"),
    ("MAPRESOURCEMANAGEROBJECT", "AcMapResourceManager", "AcMapSharedComponents"),
    ("MAPGWSUNDOOBJECT", "AcMapGWSUndoRecorder", "AcMapFeatureSourceManager"),
    ("MAPFSMRVOBJECT", "AcMapDMResourceVersionObject", "AcMapFeatureSourceManager"),
    ("MAPFSMFSDOBJECT", "AcMapFSDPersistObject", "AcMapFeatureSourceManager"),
    ("MAPMETADATAOBJECT", "AcMapMetadataPersistObject", "AcMapFeatureSourceManager"),
    ("ACMAPGISGRIDSURFACEENTITY", "AcMapGisGridSurfaceEntity", "AcMapGridLayer"),
    ("ACMAPGISGRIDSURFACEIMAGEDEF", "AcMapGisGridSurfaceImageDef", "AcMapGridLayer"),
    ("PLGRIDSYSTEM", "AcMapGridSystemEntity", "AcMapGridSystem"),
    ("PLGRIDSYSTEMDWG", "AcMapGridSystemDbObject", "AcMapGridSystem"),
    ("ACMAPPRINTLAYOUTELEMENTDBOBJECTCONTAINER", "AcMapPrintLayoutElementDbObjectContainer", "AcMapPrintLayoutSystem"),
    ("ACMAPMAPVIEWPORTDBOBJECT", "AcMapMapViewportDbObject", "AcMapPrintLayoutSystem"),
    ("ACMAPNORTHARROWDBOBJECT", "AcMapNorthArrowDbObject", "AcMapPrintLayoutSystem"),
    ("ACMAPSCALEBARDBOBJECT", "AcMapScaleBarDbObject", "AcMapPrintLayoutSystem"),
    ("ACMAPLEGENDDBOBJECT", "AcMapLegendDbObject", "AcMapPrintLayoutSystem"),
    ("ACMAPLEGENDITEMDBOBJECT", "AcMapLegendItemDbObject", "AcMapPrintLayoutSystem"),
    ("MBMAPBOOK", "AcMapMbMapBook", "AcMapMapBook"),
    ("MBMAPSHEETLAYOUTSETTINGS", "AcMapMbMapSheetLayoutSettings", "AcMapMapBook"),
    ("MBTGSETGRID", "AcMapMbTileGeneratorSettingsGrid", "AcMapMapBook"),
    ("MBTNGSETGRID", "AcMapMbTileNameGeneratorSettingsGrid", "AcMapMapBook"),
    ("IDX_HDR_DXF_NAME", "CAdeIndexHeader", "ADE_ARX"),
    ("ADEPREVIEW", "CAdePreview", "ADE_ARX"),
];

/// C++ class name of a known Map toolset object class.
pub fn cpp_class_name(dxf_name: &str) -> Option<&'static str> {
    let upper = dxf_name.trim().to_ascii_uppercase();
    OBJECT_CLASSES
        .iter()
        .find(|(name, _, _)| *name == upper)
        .map(|(_, cpp, _)| *cpp)
}

/// A map of the drawing (`AcMapDMMap`): what the layer list shows.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayMap {
    pub handle: Handle,
    pub name: String,
    /// Whether the drawing shows this map.
    pub current: bool,
    pub layers: Vec<Layer>,
}

/// A layer or a group of layers, in the order of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub handle: Handle,
    pub name: String,
    pub kind: LayerKind,
    /// Whether it is switched on. A layer in a group that is off does not show.
    pub visible: bool,
    /// How its features look, one rule for each entry of the legend.
    pub rules: Vec<StyleRule>,
    pub themes: Vec<Theme>,
}

/// What a layer shows.
#[derive(Debug, Clone, PartialEq)]
pub enum LayerKind {
    Group(Vec<Layer>),
    /// Features from outside the drawing; the id of its [`Resource`].
    Features(String),
    /// A raster or surface from outside the drawing; the id of its [`Resource`].
    Raster(String),
    /// Objects of the drawing; the name of their layer.
    Drawing(String),
    /// Everything in the drawing that no other layer shows.
    Base,
}

/// The look of some features of a layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleRule {
    /// The text of the legend entry.
    pub label: String,
    /// Which features it is for; empty for all others.
    pub filter: String,
    pub fill: Option<Color>,
    pub line: Option<Color>,
}

/// A theme of a layer with objects of the drawing (`AcMapDMThematicStyle`).
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    /// The property whose value decides.
    pub expression: String,
    pub rows: Vec<ThemeRow>,
}

/// A range of values and its look.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ThemeRow {
    pub value: Option<f64>,
    pub label: String,
    pub color: Option<Color>,
}

/// The maps of a drawing with their layers.
pub fn display_maps(document: &CadDocument) -> Vec<DisplayMap> {
    let records = || {
        document.objects.iter().filter_map(|(handle, object)| {
            let (_, data) = object.toolset_record()?;
            Some((*handle, data))
        })
    };
    let mut resources = HashMap::new();
    for (_, data) in records().filter(|(_, data)| data.cpp_class_name == "AcMapResourceManager") {
        if let Ok(record) = data.native_record() {
            resources.extend(Resource::all_of(&record).into_iter().map(|resource| (resource.id.clone(), resource)));
        }
    }
    let list = LayerList { document, resources };
    let mut maps = Vec::new();
    for (_, data) in records().filter(|(_, data)| data.cpp_class_name == "AcMapDMMapManager") {
        let Ok(manager) = data.native_record() else { continue };
        let current = manager.reference("current");
        for handle in manager.references("map") {
            let Some(map) = list.record(handle).filter(|map| map.class_name == "AcMapDMMap") else { continue };
            maps.push(DisplayMap {
                handle,
                name: map.text("name").unwrap_or_default().to_string(),
                current: current == Some(handle),
                layers: list.layers(&map, MAX_DEPTH),
            });
        }
    }
    maps
}

/// How deep groups may be in each other; a damaged file could hold a circle.
const MAX_DEPTH: usize = 32;

struct LayerList<'a> {
    document: &'a CadDocument,
    resources: HashMap<String, Resource>,
}

impl LayerList<'_> {
    fn record(&self, handle: Handle) -> Option<AecRecord> {
        self.document.objects.get(&handle)?.toolset_record()?.1.native_record().ok()
    }

    fn layers(&self, container: &AecRecord, depth: usize) -> Vec<Layer> {
        container.references("child").into_iter().filter_map(|handle| self.layer(handle, depth)).collect()
    }

    fn layer(&self, handle: Handle, depth: usize) -> Option<Layer> {
        let record = self.record(handle)?;
        let text = |name: &str| Some(record.text(name)?.to_string());
        let kind = match record.class_name.as_str() {
            "AcMapDMGroup" => LayerKind::Group(self.layers(&record, depth.checked_sub(1)?)),
            "AcMapDMGisVectorElement" => LayerKind::Features(text("resource")?),
            "AcMapDMGisGridElement" => LayerKind::Raster(text("resource")?),
            "AcMapDMLayerElement" => LayerKind::Drawing(text("layer")?),
            "AcMapDMBaseElement" => LayerKind::Base,
            _ => return None,
        };
        let rules = match &kind {
            LayerKind::Features(id) | LayerKind::Raster(id) => self.resources.get(id).map(Resource::rules),
            _ => None,
        };
        let themes = record.references("style_reference").into_iter().filter_map(|style| self.theme(style));
        Some(Layer {
            handle,
            name: text("name")?,
            visible: record.integer("visible")? != 0,
            rules: rules.unwrap_or_default(),
            themes: themes.collect(),
            kind,
        })
    }

    /// The theme a style reference of a layer leads to.
    fn theme(&self, reference: Handle) -> Option<Theme> {
        let style = self.record(self.record(reference)?.reference("style")?)?;
        if style.class_name != "AcMapDMThematicStyle" {
            return None;
        }
        let table = self.record(style.reference("table")?)?;
        // The items of a column follow each other.
        let count = usize::try_from(table.integer("rows")?).ok().filter(|count| *count > 0)?;
        let items: Vec<&AecValue> = table.all("item").collect();
        let mut rows = vec![ThemeRow::default(); count.min(items.len())];
        for column in items.chunks(count) {
            for (row, item) in rows.iter_mut().zip(column) {
                let AecValue::Reference(item, _) = item else { continue };
                let Some(item) = self.record(*item) else { continue };
                match item.class_name.as_str() {
                    "AcMapDMThematicTableItemDataValue" => row.value = item.real("value"),
                    "AcMapDMThematicTableItemLegendText" => {
                        row.label = item.text("text").unwrap_or_default().to_string();
                    }
                    "AcMapDMThematicTableItemColor" => row.color = item.get("colour").and_then(color),
                    _ => {}
                }
            }
        }
        Some(Theme {
            name: style.text("name")?.to_string(),
            expression: style.text("expression")?.to_string(),
            rows,
        })
    }
}

/// The colour of a stored one: its value is a method byte, then red, green and
/// blue or the index.
fn color(value: &AecValue) -> Option<Color> {
    let AecValue::Color(index, value, ..) = value else { return None };
    let [method, red, green, blue] = value.to_be_bytes();
    Some(match method {
        0xC0 => Color::ByLayer,
        0xC1 => Color::ByBlock,
        0xC2 => Color::from_rgb(red, green, blue),
        0xC3 => Color::from_index(blue.into()),
        _ => Color::from_index(*index),
    })
}

/// A document the map uses, as kept in the drawing (`AcMapResourceManager`).
#[derive(Debug, Clone, PartialEq)]
pub struct Resource {
    pub id: String,
    pub name: String,
    /// What it is: `LayerDefinition`, `FeatureSource`, `MapDefinition` ...
    pub kind: String,
    /// The whole document in XML.
    pub content: String,
}

impl Resource {
    /// Every document in the record of the resource manager.
    pub fn all_of(record: &AecRecord) -> Vec<Self> {
        let resource = |resource: &AecRecord| {
            let text = |name: &str| Some(resource.text(name)?.to_string());
            Some(Self { id: text("id")?, name: text("name")?, kind: text("kind")?, content: text("content")? })
        };
        record.objects("resource").filter_map(resource).collect()
    }

    /// The looks a layer definition gives its features, for every scale range
    /// and geometry type it lists.
    pub fn rules(&self) -> Vec<StyleRule> {
        let rules = elements(&self.content, "CompositeRule").chain(elements(&self.content, "ColorRule"));
        rules.map(StyleRule::of).collect()
    }
}

impl StyleRule {
    fn of(rule: &str) -> Self {
        let first = |tag: &str| elements(rule, tag).next().map(unescaped).unwrap_or_default();
        let parameter = |name: &str| {
            let given = elements(rule, "Override").find(|given| elements(given, "ParameterIdentifier").next() == Some(name))?;
            argb(elements(given, "ParameterValue").next()?)
        };
        Self {
            label: first("LegendLabel"),
            filter: first("Filter"),
            fill: parameter("FILLCOLOR").or_else(|| argb(elements(rule, "ExplicitColor").next()?)),
            line: parameter("LINECOLOR"),
        }
    }
}

/// The contents of each element of that name. The elements asked for here have
/// no attributes and are never inside one of the same name.
fn elements<'a>(xml: &'a str, tag: &str) -> impl Iterator<Item = &'a str> {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut rest = xml;
    std::iter::from_fn(move || {
        let (_, after) = rest.split_once(&open)?;
        let (content, after) = after.split_once(&close)?;
        rest = after;
        Some(content)
    })
}

fn unescaped(text: &str) -> String {
    let names = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")];
    names.iter().fold(text.to_string(), |text, (name, character)| text.replace(name, character))
}

/// A colour written as `ffbdbdbd` or `0xffbdbdbd`, opacity first.
fn argb(text: &str) -> Option<Color> {
    let digits = text.trim();
    let digits = digits.strip_prefix("0x").unwrap_or(digits);
    let value = u32::from_str_radix(digits, 16).ok().filter(|_| digits.len() == 8)?;
    let [_, red, green, blue] = value.to_be_bytes();
    Some(Color::from_rgb(red, green, blue))
}

/// The legend of a viewport (`AcMapLegendDbObject`).
#[derive(Debug, Clone, PartialEq)]
pub struct Legend {
    pub title: String,
    pub viewport: Option<Handle>,
    /// The table entity (`AcMapDMLegend`) that draws it, see [`LegendTable`].
    pub table: Option<Handle>,
    /// Its entries, see [`LegendItem`].
    pub items: Vec<Handle>,
}

impl Legend {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcMapLegendDbObject").then_some(())?;
        Some(Self {
            title: record.text("title")?.to_string(),
            viewport: record.reference("viewport"),
            table: record.reference("table"),
            items: record.references("item"),
        })
    }
}

/// An entry of a legend (`AcMapLegendItemDbObject`). Its colours are those of
/// the [`Layer`] it is for.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendItem {
    pub text: String,
    pub layer: Option<Handle>,
    pub shown: bool,
    pub order: i32,
}

impl LegendItem {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcMapLegendItemDbObject").then_some(())?;
        Some(Self {
            text: record.text("text")?.to_string(),
            layer: record.reference("element"),
            shown: record.integer("shown")? != 0,
            order: record.integer("order")?,
        })
    }
}

/// The table entity of a legend (`AcMapDMLegend`), which holds its cells.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendTable {
    pub insertion: Vector3,
    pub direction: Vector3,
    pub normal: Vector3,
    /// The block with the lines, texts and symbols of the table as drawn.
    pub block: Option<Handle>,
    pub column_widths: Vec<f64>,
    pub rows: Vec<LegendRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LegendRow {
    pub height: f64,
    pub cells: Vec<LegendCell>,
}

/// What a cell of a legend shows first.
#[derive(Debug, Clone, PartialEq)]
pub enum LegendCell {
    Empty,
    Text(String),
    /// A block with one [`LegendSymbol`] in it.
    Symbol(Handle),
}

impl LegendCell {
    fn of(cell: &AecRecord) -> Self {
        let content = cell.object("content");
        let text = || Some(Self::Text(content?.object("value")?.text("text")?.to_string()));
        content.and_then(|content| content.reference("block")).map(Self::Symbol).or_else(text).unwrap_or(Self::Empty)
    }
}

impl LegendTable {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcMapDMLegend").then_some(())?;
        let row = |row: &AecRecord| {
            Some(LegendRow { height: row.real("height")?, cells: row.objects("cell").map(LegendCell::of).collect() })
        };
        Some(Self {
            insertion: record.point("insertion")?,
            direction: record.point("direction")?,
            normal: record.point("normal")?,
            block: record.reference("block"),
            column_widths: record.objects("column").map(|column| column.real("width")).collect::<Option<_>>()?,
            rows: record.objects("row").map(row).collect::<Option<_>>()?,
        })
    }
}

/// The entity in the block of a legend cell that draws the symbol of a layer
/// (`AcMapVectorLegendEntity`).
#[derive(Debug, Clone, PartialEq)]
pub struct LegendSymbol {
    pub layer: Option<Handle>,
    pub min: Vector3,
    pub max: Vector3,
}

impl LegendSymbol {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcMapVectorLegendEntity").then_some(())?;
        Some(Self { layer: record.reference("element"), min: record.point("min")?, max: record.point("max")? })
    }
}

/// A map book (`AcMapMbMapBook`): a map cut into tiles, one sheet for each.
#[derive(Debug, Clone, PartialEq)]
pub struct MapBook {
    pub name: String,
    /// The path of its sheet set.
    pub sheet_set: String,
    pub tiles: Vec<MapTile>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapTile {
    pub id: i32,
    pub name: String,
    pub lower_left: Vector3,
    pub size: Vector2,
    /// Whether the book has a sheet of it.
    pub included: bool,
    pub sheets: Vec<Handle>,
    /// Direction and [`Self::id`] of the tiles around it. Directions count
    /// clockwise from 0, north, in steps of 45 degrees.
    pub neighbours: Vec<(i32, i32)>,
}

impl MapBook {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcMapMbMapBook").then_some(())?;
        let tile = |tile: &AecRecord| {
            let long = |value: &AecValue| match value {
                AecValue::Long(value) => Some(*value),
                _ => None,
            };
            let directions = tile.all("direction").filter_map(long);
            Some(MapTile {
                id: tile.integer("id")?,
                name: tile.text("name")?.to_string(),
                lower_left: tile.point("lower_left")?,
                size: Vector2::new(tile.real("width")?, tile.real("height")?),
                included: tile.integer("included")? != 0,
                sheets: tile.references("sheet"),
                neighbours: directions.zip(tile.all("neighbour").filter_map(long)).collect(),
            })
        };
        Some(Self {
            name: record.text("name")?.to_string(),
            sheet_set: record.text("sheet_set")?.to_string(),
            tiles: record.objects("tile").map(tile).collect::<Option<_>>()?,
        })
    }
}

/// The scale bar of a viewport (`AcMapScaleBarDbObject`).
#[derive(Debug, Clone, PartialEq)]
pub struct ScaleBar {
    pub viewport: Option<Handle>,
    /// The block reference that draws it.
    pub insert: Option<Handle>,
    /// Length on paper for a length of one on the ground.
    pub scale: f64,
    /// Length of a division on the ground, and its unit (an `$INSUNITS` code).
    pub division: f64,
    pub unit: i32,
    /// The same on paper.
    pub paper_division: f64,
    pub paper_unit: i32,
    pub unit_name: String,
}

impl ScaleBar {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcMapScaleBarDbObject").then_some(())?;
        Some(Self {
            viewport: record.reference("viewport"),
            insert: record.reference("insert"),
            scale: record.real("scale")?,
            division: record.real("division")?,
            unit: record.integer("unit")?,
            paper_division: record.real("paper_division")?,
            paper_unit: record.integer("paper_unit")?,
            unit_name: record.text("unit_name")?.to_string(),
        })
    }
}

/// The north arrow of a viewport (`AcMapNorthArrowDbObject`).
#[derive(Debug, Clone, PartialEq)]
pub struct NorthArrow {
    pub viewport: Option<Handle>,
    /// The block reference that draws it.
    pub insert: Option<Handle>,
    /// In radians. The block is drawn turned already.
    pub rotation: f64,
}

impl NorthArrow {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcMapNorthArrowDbObject").then_some(())?;
        Some(Self {
            viewport: record.reference("viewport"),
            insert: record.reference("insert"),
            rotation: record.real("rotation")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::record::{blank_record, written_record, AecField};
    use crate::types::DxfVersion;

    fn field(name: &str, value: AecValue) -> AecField {
        AecField { name: name.into(), value }
    }

    fn object(mut record: AecRecord, name: &str, members: Vec<AecRecord>) -> AecRecord {
        let count = record.fields.iter().position(|field| field.name == name).unwrap();
        record.fields[count].value = AecValue::Long(members.len() as i32);
        let members = members.into_iter().map(|member| field(name.trim_end_matches('s'), AecValue::Object(Box::new(member))));
        record.fields.splice(count + 1..count + 1, members);
        record
    }

    #[test]
    fn the_cells_of_a_legend_are_texts_and_symbols() {
        let filled = |kind: i32, value: AecField| {
            let mut content = blank_record("AcDbTableContent");
            content.fields[0].value = AecValue::Long(kind);
            content.fields.insert(1, value);
            object(blank_record("AcDbTableCell"), "contents", vec![content])
        };
        let mut text = blank_record("AcDbTableValue");
        text.fields[0].value = AecValue::Long(1);
        text.fields.retain(|field| !field.name.is_empty() || !matches!(field.value, AecValue::Long(_)));
        text.set("text", AecValue::Text("Roads".into()));
        let symbol = Handle::new(0x2A);
        let cells = vec![
            filled(4, field("block", AecValue::Reference(symbol, 5))),
            filled(1, field("value", AecValue::Object(Box::new(text)))),
            blank_record("AcDbTableCell"),
        ];
        let row = object(blank_record("AcDbTableRow"), "cells", cells);
        for version in [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
            let row = written_record(&row, version).unwrap();
            let cells: Vec<LegendCell> = row.objects("cell").map(LegendCell::of).collect();
            assert_eq!(cells, [LegendCell::Symbol(symbol), LegendCell::Text("Roads".into()), LegendCell::Empty]);
        }
    }

    #[test]
    fn a_layer_definition_gives_labels_and_colours() {
        let given = |name: &str, value: &str| {
            format!("<Override><ParameterIdentifier>{name}</ParameterIdentifier> <ParameterValue>{value}</ParameterValue></Override>")
        };
        let content = format!(
            "<CompositeRule><LegendLabel>A &amp;lt; B</LegendLabel><Filter>W &lt; 5</Filter>{}{}</CompositeRule>
             <ColorRule><LegendLabel></LegendLabel><Color><ExplicitColor>FF00FF00</ExplicitColor></Color></ColorRule>",
            given("FILLCOLOR", "0xffbdbdbd"),
            given("LINECOLOR", "%LINECOLOR%"),
        );
        let resource = Resource { id: String::new(), name: String::new(), kind: "LayerDefinition".into(), content };
        let fill = |red, green, blue| Some(Color::from_rgb(red, green, blue));
        let one = StyleRule { label: "A &lt; B".into(), filter: "W < 5".into(), fill: fill(0xBD, 0xBD, 0xBD), line: None };
        assert_eq!(resource.rules(), [one, StyleRule { fill: fill(0, 255, 0), ..Default::default() }]);
    }
}
