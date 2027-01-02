//! Mechanical toolset objects: what the fields of their records mean.
//!
//! Read a record with [`ToolsetEntity::native_record`] or
//! [`CadDocument::native_record`], then make the view of its class from it:
//! [`Balloon`], [`BalloonStyle`], [`BomRow`], [`DataEntry`], [`PartsList`],
//! [`PartReference`], [`Datum`], [`Note`], [`SectionSymbol`], [`DetailSymbol`],
//! [`ViewLabel`], [`HolePoint`], [`HoleTable`] and [`StandardPart`]. A view is
//! a copy for reading; to change a record, set its fields and write it back
//! with [`set_native_record`]. [`transform_record`] moves one. With the feature
//! `arch`, `add_mechanical_objects` adds new ones.
//!
//! Annotations keep an `insertion` that is not where they are drawn: a
//! balloon, datum, weld symbol or note is at its `position`. The item number
//! of a balloon is in the BOM row it points to. Texts are as stored: an item,
//! name or caption may be a rule such as `=<NAME>` instead of its result.
//!
//! [`ToolsetEntity::native_record`]: super::ToolsetEntity::native_record
//! [`CadDocument::native_record`]: crate::CadDocument::native_record
//! [`set_native_record`]: super::record::set_native_record

#[cfg(feature = "arch")]
mod build;
mod transform;

use super::record::{AecRecord, AecValue};
use crate::types::{Handle, Vector3};

#[cfg(feature = "arch")]
pub(in crate::classes) use build::application;
#[cfg(feature = "arch")]
pub use build::{add_mechanical_objects, MechanicalObject, NewMechanicalObject, ToleranceSymbol};
pub use transform::transform_record;

/// The text of an owned text object, as in `name`, `caption` and `title`.
fn inner_text(record: &AecRecord, name: &str) -> Option<String> {
    Some(record.object(name)?.text("text")?.to_string())
}

fn texts(record: &AecRecord, name: &str) -> Vec<String> {
    let text = |value: &AecValue| match value {
        AecValue::Text(text) => Some(text.clone()),
        _ => None,
    };
    record.all(name).filter_map(text).collect()
}

/// A reference that may point into another drawing; only one that stays in
/// this drawing has a handle.
fn local_reference(record: &AecRecord, name: &str) -> Option<Handle> {
    record.object(name)?.reference("id")
}

/// A leader of an annotation.
#[derive(Debug, Clone, PartialEq)]
pub struct Leader {
    /// Every way from the annotation to an arrow. All start with the same
    /// point, and a fork repeats the points before it.
    pub paths: Vec<Vec<Vector3>>,
    /// Length left out at the start of a path, where the annotation is.
    pub start_gap: f64,
    /// Arrow kind; -1 takes that of the standard.
    pub arrow_type: i32,
}

impl Leader {
    fn of(record: &AecRecord) -> Option<Self> {
        let mut paths = Vec::new();
        follow(record.object("root")?, Vec::new(), &mut paths)?;
        Some(Self { paths, start_gap: record.real("start_gap")?, arrow_type: record.integer("arrow_type")? })
    }

    fn all(record: &AecRecord) -> Option<Vec<Self>> {
        record.objects("leader").map(Self::of).collect()
    }

    /// The points the arrows are at.
    pub fn arrows(&self) -> impl Iterator<Item = Vector3> + '_ {
        self.paths.iter().filter_map(|path| path.last().copied())
    }
}

fn follow(node: &AecRecord, mut path: Vec<Vector3>, paths: &mut Vec<Vec<Vector3>>) -> Option<()> {
    path.push(node.point("point")?);
    let mut next = node.objects("node").peekable();
    if next.peek().is_none() {
        paths.push(path);
        return Some(());
    }
    next.try_for_each(|node| follow(node, path.clone(), paths))
}

/// A balloon (`AcmBalloon`).
#[derive(Debug, Clone, PartialEq)]
pub struct Balloon {
    pub position: Vector3,
    pub scale: f64,
    pub leaders: Vec<Leader>,
    /// The [`BomRow`]s it shows, one balloon next to the other.
    pub rows: Vec<Handle>,
    /// The BOM standard, which holds the [`BalloonStyle`].
    pub standard: Option<Handle>,
}

impl Balloon {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcmBalloon").then_some(())?;
        Some(Self {
            position: record.point("position")?,
            scale: record.real("scale")?,
            leaders: Leader::all(record)?,
            rows: record.references("row"),
            standard: record.reference("symbol_standard"),
        })
    }
}

/// How a BOM standard draws balloons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BalloonStyle {
    pub kind: i32,
    pub text_height: f64,
    /// Diameter in text heights.
    pub size_factor: f64,
}

impl BalloonStyle {
    /// From the record of a BOM standard.
    pub fn of(record: &AecRecord) -> Option<Self> {
        let balloon = record.object("balloon")?;
        Some(Self {
            kind: balloon.integer("type")?,
            text_height: balloon.real("text_height")?,
            size_factor: balloon.real("size_factor")?,
        })
    }

    /// The radius of a circular balloon at scale 1.
    pub fn radius(&self) -> f64 {
        self.size_factor * self.text_height / 2.0
    }
}

/// A row of a bill of materials (`AcmBomRow`, `AcmBomRowStruct`).
#[derive(Debug, Clone, PartialEq)]
pub struct BomRow {
    pub item: String,
    /// The [`DataEntry`] with the attributes of the part.
    pub data_entry: Option<Handle>,
    pub balloons: Vec<Handle>,
    /// The rows of the parts of an assembly.
    pub children: Vec<Handle>,
}

impl BomRow {
    pub fn of(record: &AecRecord) -> Option<Self> {
        Some(Self {
            item: inner_text(record, "item")?,
            data_entry: record.reference("data_entry"),
            balloons: record.references("balloon"),
            children: record.references("child_row"),
        })
    }
}

/// What is known of a part (`AcmDataEntry`, `AcmDataEntryPart`,
/// `AcmDataEntryBlock`).
#[derive(Debug, Clone, PartialEq)]
pub struct DataEntry {
    pub number: i32,
    /// Names and values, in stored order.
    pub attributes: Vec<(String, String)>,
    /// The part references and standard parts it describes.
    pub references: Vec<Handle>,
    pub rows: Vec<Handle>,
}

impl DataEntry {
    pub fn of(record: &AecRecord) -> Option<Self> {
        record.class_name.starts_with("AcmDataEntry").then_some(())?;
        let attribute = |record: &AecRecord| Some((inner_text(record, "name")?, inner_text(record, "value")?));
        Some(Self {
            number: record.integer("number")?,
            attributes: record.objects("attribute").map(attribute).collect::<Option<_>>()?,
            references: record.references("reference"),
            rows: record.references("row"),
        })
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
    }
}

/// A parts list (`AcmPartList`).
///
/// Its stored picture is in its own axes, with `insertion`, the lower right
/// corner, as origin.
#[derive(Debug, Clone, PartialEq)]
pub struct PartsList {
    pub insertion: Vector3,
    pub x_axis: Vector3,
    pub y_axis: Vector3,
    pub scale: f64,
    /// Size before `scale`.
    pub width: f64,
    pub height: f64,
    pub title: String,
    /// Column number in the BOM standard and width, from left to right.
    pub columns: Vec<(i32, f64)>,
    pub bom: Option<Handle>,
    /// The [`BomRow`]s it lists.
    pub rows: Vec<Handle>,
    pub standard: Option<Handle>,
}

impl PartsList {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let list = record.object("list")?;
        let columns = list.all("column").filter_map(|value| match value {
            AecValue::Short(column) => Some(i32::from(*column)),
            _ => None,
        });
        Some(Self {
            insertion: record.point("insertion")?,
            x_axis: record.point("x_axis")?,
            y_axis: record.point("y_axis")?,
            scale: record.real("scale")?,
            width: list.real("width")?,
            height: list.real("height")?,
            title: inner_text(list, "title")?,
            columns: columns.zip(list.reals("column_width")).collect(),
            bom: list.reference("bom"),
            rows: list.references("row"),
            standard: record.reference("symbol_standard"),
        })
    }
}

/// The mark that makes a place in the drawing a part (`AcmPartRef`).
#[derive(Debug, Clone, PartialEq)]
pub struct PartReference {
    pub insertion: Vector3,
    pub data_entry: Option<Handle>,
}

impl PartReference {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcmPartRef").then_some(())?;
        Some(Self { insertion: record.point("insertion")?, data_entry: record.reference("data_entry") })
    }
}

/// A datum identifier (`AcmDatumId`) or another identifier (`AcmId`).
#[derive(Debug, Clone, PartialEq)]
pub struct Datum {
    pub position: Vector3,
    pub scale: f64,
    pub text: String,
    pub leaders: Vec<Leader>,
    pub standard: Option<Handle>,
}

impl Datum {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let id = record.object("id")?;
        Some(Self {
            position: id.point("position")?,
            scale: record.real("scale")?,
            text: id.text("text")?.to_string(),
            leaders: Leader::all(record)?,
            standard: record.reference("symbol_standard"),
        })
    }
}

/// A feature control frame (`AcmFCF`): up to two rows that share their left end.
#[derive(Debug, Clone, PartialEq)]
pub struct ToleranceFrame {
    /// The middle of the left end of the first row.
    pub position: Vector3,
    pub scale: f64,
    pub rows: Vec<ToleranceRow>,
    pub leaders: Vec<Leader>,
    pub standard: Option<Handle>,
}

/// A row of a [`ToleranceFrame`].
#[derive(Debug, Clone, PartialEq)]
pub struct ToleranceRow {
    /// The number of its characteristic, as in [`ToleranceSymbol`].
    pub symbol: i32,
    pub tolerance: String,
    pub datums: Vec<String>,
}

impl ToleranceFrame {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcmFCF").then_some(())?;
        let text = record.object("text")?;
        let texts = |name| -> Vec<&str> {
            text.all(name).filter_map(|value| if let AecValue::Text(text) = value { Some(text.as_str()) } else { None }).collect()
        };
        let symbols = text.all("symbol").filter_map(|value| if let AecValue::Short(symbol) = value { Some(i32::from(*symbol)) } else { None });
        let (datums, tolerances) = (texts("datum"), texts("tolerance"));
        let rows = symbols.enumerate().filter(|(_, symbol)| *symbol != 0).map(|(row, symbol)| ToleranceRow {
            symbol,
            tolerance: tolerances.get(row).copied().unwrap_or_default().to_string(),
            // The rows take turns, after a pair of other texts.
            datums: (1..4).filter_map(|k| datums.get(2 * k + row)).filter(|datum| !datum.is_empty()).map(|d| d.to_string()).collect(),
        });
        Some(Self {
            position: text.point("position")?,
            scale: record.real("scale")?,
            rows: rows.collect(),
            leaders: Leader::all(record)?,
            standard: record.reference("symbol_standard"),
        })
    }
}

/// A welding symbol (`AcmWelding`) with one weld, on the arrow side.
#[derive(Debug, Clone, PartialEq)]
pub struct WeldSymbol {
    /// Where the leader meets the reference line.
    pub position: Vector3,
    pub scale: f64,
    /// The number of its kind: 6 is a fillet weld.
    pub kind: i32,
    pub size: String,
    pub leaders: Vec<Leader>,
    pub standard: Option<Handle>,
}

impl WeldSymbol {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcmWelding").then_some(())?;
        let text = record.object("text")?;
        let mut sides = text.objects("side");
        let side = sides.next().filter(|_| sides.next().is_none())?;
        let size = side.all("text").nth(1).and_then(|value| if let AecValue::Text(text) = value { Some(text.clone()) } else { None });
        Some(Self {
            position: text.point("position")?,
            scale: record.real("scale")?,
            kind: side.integer("kind")?,
            size: size.unwrap_or_default(),
            leaders: Leader::all(record)?,
            standard: record.reference("symbol_standard"),
        })
    }
}

/// A note with leaders (`AmdtNote`).
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub texts: Vec<NoteText>,
    pub leaders: Vec<Leader>,
    pub standard: Option<Handle>,
}

/// A text of a [`Note`], a multiline text with its format codes.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteText {
    pub position: Vector3,
    /// Where the multiline text itself is inserted, by its `attachment` point.
    pub insertion: Vector3,
    pub x_axis: Vector3,
    pub normal: Vector3,
    pub text: String,
    pub text_height: f64,
    pub width: f64,
    pub attachment: i32,
    pub text_style: Option<Handle>,
}

impl Note {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AmdtNote").then_some(())?;
        let text = |record: &AecRecord| {
            let text = record.object("text")?;
            Some(NoteText {
                position: record.point("position")?,
                insertion: text.point("insertion")?,
                x_axis: text.point("x_axis")?,
                normal: text.point("normal")?,
                text: text.text("text")?.to_string(),
                text_height: text.real("text_height")?,
                width: text.real("width")?,
                attachment: text.integer("attachment")?,
                text_style: text.reference("text_style"),
            })
        };
        Some(Self {
            texts: record.objects("text").map(text).collect::<Option<_>>()?,
            leaders: Leader::all(record)?,
            standard: record.reference("symbol_standard"),
        })
    }
}

/// The line of a section with its names (`AmdtSectionSym`).
#[derive(Debug, Clone, PartialEq)]
pub struct SectionSymbol {
    pub scale: f64,
    pub points: Vec<Vector3>,
    /// The name at each point and its distance from it.
    pub names: Vec<(String, Vector3)>,
    /// Text of the label, a rule.
    pub label: String,
    /// The [`ViewLabel`].
    pub label_entity: Option<Handle>,
    pub standard: Option<Handle>,
}

impl SectionSymbol {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AmdtSectionSym").then_some(())?;
        Some(Self {
            scale: record.real("scale")?,
            points: record.points("point"),
            names: texts(record, "name").into_iter().zip(record.points("name_offset")).collect(),
            label: record.text("label")?.to_string(),
            label_entity: local_reference(record, "label_entity"),
            standard: record.reference("symbol_standard"),
        })
    }
}

/// The circle around a detail with its name (`AmdtDetailSym`).
#[derive(Debug, Clone, PartialEq)]
pub struct DetailSymbol {
    pub scale: f64,
    pub center: Vector3,
    pub radius: f64,
    /// From the center to the name.
    pub name_offset: Vector3,
    pub name: String,
    /// Text of the label, a rule.
    pub label: String,
    /// The [`ViewLabel`].
    pub label_entity: Option<Handle>,
    pub standard: Option<Handle>,
}

impl DetailSymbol {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AmdtDetailSym").then_some(())?;
        Some(Self {
            scale: record.real("scale")?,
            center: record.point("center")?,
            radius: record.real("radius")?,
            name_offset: record.point("offset")?,
            name: record.text("name")?.to_string(),
            label: record.text("label")?.to_string(),
            label_entity: record.reference("label_entity"),
            standard: record.reference("symbol_standard"),
        })
    }
}

/// The label at the view of a section or detail (`AmdtSectionSymLabel`,
/// `AmdtDetailSymLabel`). Its text is in the symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewLabel {
    pub position: Vector3,
    pub scale: f64,
    /// The [`SectionSymbol`] or [`DetailSymbol`].
    pub symbol: Option<Handle>,
}

impl ViewLabel {
    pub fn of(record: &AecRecord) -> Option<Self> {
        record.class_name.ends_with("SymLabel").then_some(())?;
        Some(Self {
            position: record.point("position")?,
            scale: record.real("scale")?,
            symbol: record.reference("symbol").or_else(|| local_reference(record, "symbol")),
        })
    }
}

/// A hole of a hole chart (`AcAmgHoleChartPoint`) or its zero point
/// (`AcAmgHoleChartOrigin`).
#[derive(Debug, Clone, PartialEq)]
pub struct HolePoint {
    pub insertion: Vector3,
    /// The zero point the hole is measured from.
    pub origin: Option<Handle>,
    /// Values and texts of the hole, such as its diameter and depth.
    pub data: Vec<(f64, String)>,
    pub standard: Option<Handle>,
}

impl HolePoint {
    pub fn of(record: &AecRecord) -> Option<Self> {
        matches!(record.class_name.as_str(), "AcAmgHoleChartPoint" | "AcAmgHoleChartOrigin").then_some(())?;
        let datum = |datum: &AecRecord| Some((datum.real("value")?, inner_text(datum, "text").unwrap_or_default()));
        Some(Self {
            insertion: record.point("insertion")?,
            origin: local_reference(record, "origin"),
            data: record.objects("datum").map(datum).collect::<Option<_>>()?,
            standard: record.reference("symbol_standard"),
        })
    }
}

/// A table of a hole chart (`AcAmgHoleChartCompleteTable`,
/// `AcAmgHoleChartOverviewTable`).
#[derive(Debug, Clone, PartialEq)]
pub struct HoleTable {
    pub insertion: Vector3,
    pub x_axis: Vector3,
    pub y_axis: Vector3,
    pub scale: f64,
    pub title: String,
    pub heading_text_height: f64,
    pub row_text_height: f64,
    /// Widths of the columns of the standard, shown or not.
    pub column_widths: Vec<f64>,
    /// The zero point of the chart.
    pub origin: Option<Handle>,
    pub standard: Option<Handle>,
}

impl HoleTable {
    pub fn of(record: &AecRecord) -> Option<Self> {
        Some(Self {
            insertion: record.point("insertion")?,
            x_axis: record.point("x_axis")?,
            y_axis: record.point("y_axis")?,
            scale: record.real("scale")?,
            title: inner_text(record, "title").unwrap_or_default(),
            heading_text_height: record.real("heading_text_height")?,
            row_text_height: record.real("row_text_height")?,
            column_widths: record.objects("column").map(|column| column.real("width")).collect::<Option<_>>()?,
            origin: local_reference(record, "origin"),
            standard: record.reference("symbol_standard"),
        })
    }
}

/// A view of a standard part or hole (`AmgStdPart`).
#[derive(Debug, Clone, PartialEq)]
pub struct StandardPart {
    pub origin: Vector3,
    pub x_axis: Vector3,
    pub y_axis: Vector3,
    /// Scale the part was drawn with; drawings of old releases have none.
    pub scale: Option<f64>,
    pub curves: Vec<PartCurve>,
    /// The part references with its data.
    pub part_references: Vec<Handle>,
}

/// A curve of a [`StandardPart`], in world coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PartCurve {
    /// Key of the layer in the layer table of the toolset.
    pub layer_key: String,
    pub shape: CurveShape,
    /// Where the curve changes its layer: each part ends at the given length of
    /// a line or angle of a circle or arc. Empty when it has one layer.
    pub pieces: Vec<(f64, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CurveShape {
    Line { start: Vector3, end: Vector3 },
    /// A line drawn past its ends by `overshoot`.
    Centerline { start: Vector3, end: Vector3, overshoot: f64 },
    Circle { center: Vector3, normal: Vector3, radius: f64 },
    /// From the direction `start` counterclockwise to the direction `end`.
    Arc { center: Vector3, normal: Vector3, radius: f64, start: Vector3, end: Vector3 },
    /// Any other curve: the name of its class and its fields.
    Other(AecRecord),
}

impl StandardPart {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AmgStdPart").then_some(())?;
        let system = record.object("system")?;
        let mut pieces = record.objects("sub_entity");
        let curves = record.objects("curve").map(|curve| PartCurve::of(curve, pieces.next())).collect::<Option<_>>()?;
        Some(Self {
            origin: system.point("origin")?,
            x_axis: system.point("x_axis")?,
            y_axis: system.point("y_axis")?,
            scale: record.real("part_scale"),
            curves,
            part_references: record.references("part_reference"),
        })
    }
}

impl PartCurve {
    fn of(record: &AecRecord, pieces: Option<&AecRecord>) -> Option<Self> {
        let curve = record.body()?;
        let shape = match curve.class_name.as_str() {
            "GeDbLine" => CurveShape::Line { start: curve.point("start")?, end: curve.point("end")? },
            "GeDbCenterline" => CurveShape::Centerline {
                start: curve.point("start")?,
                end: curve.point("end")?,
                overshoot: curve.real("overshoot")?,
            },
            "GeDbCircle" => CurveShape::Circle {
                center: curve.point("center")?,
                normal: curve.point("normal")?,
                radius: curve.real("radius")?,
            },
            "GeDbArc" => CurveShape::Arc {
                center: curve.point("center")?,
                normal: curve.point("normal")?,
                radius: curve.real("radius")?,
                start: curve.point("start_vector")?,
                end: curve.point("end_vector")?,
            },
            _ => CurveShape::Other(curve.clone()),
        };
        let pieces = pieces.map_or_else(Vec::new, |pieces| {
            pieces.reals("end_parameter").into_iter().zip(texts(pieces, "layer_key")).collect()
        });
        Some(Self { layer_key: curve.text("layer_key").unwrap_or_default().to_string(), shape, pieces })
    }
}
