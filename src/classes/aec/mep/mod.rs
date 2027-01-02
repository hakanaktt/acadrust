//! MEP objects: what the fields of their records mean.
//!
//! Read a record with [`ToolsetEntity::native_record`] or
//! [`CadDocument::native_record`], then make the view of its class from it:
//! [`Run`], [`FlexRun`], [`Fitting`], [`FittingShape`], [`Wire`],
//! [`SchematicPipe`], [`Part`], [`PartStyle`] and [`CurveLabel`];
//! [`connectors`] and [`properties`] read what most of them have. A view is a
//! copy for reading; to change a record, set the fields of its
//! [`AecRecord::body_mut`] and write it back with [`set_native_record`].
//! [`transform_record`] moves one.
//!
//! [`ToolsetEntity::native_record`]: crate::classes::ToolsetEntity::native_record
//! [`CadDocument::native_record`]: crate::CadDocument::native_record
//! [`set_native_record`]: super::set_native_record

#[cfg(feature = "arch")]
mod build;
mod transform;

use super::record::{AecRecord, AecValue};
use crate::types::{Handle, Vector2, Vector3};

pub use crate::classes::record::Frame;
#[cfg(feature = "arch")]
pub use build::{add_mep_objects, MepObject, NewMepObject, RunKind, RunSection};
pub use transform::transform_record;

fn body<'a>(record: &'a AecRecord, classes: &[&str]) -> Option<&'a AecRecord> {
    classes.contains(&record.class_name.as_str()).then(|| record.body())?
}

/// An end or branch of an object where others connect.
#[derive(Debug, Clone, PartialEq)]
pub struct Connector {
    pub id: i32,
    /// In the axes of the object.
    pub direction: Vector3,
    pub system: Option<Handle>,
    /// The objects that connect here, each with the `id` of its connector.
    pub connected: Vec<(Handle, i32)>,
}

/// The connectors of a run, fitting, wire, device or other part.
pub fn connectors(record: &AecRecord) -> Vec<Connector> {
    let connector = |connector: &AecRecord| {
        let ids = connector.all("connected_id").filter_map(|id| match id {
            AecValue::Long(id) => Some(*id),
            _ => None,
        });
        Some(Connector {
            id: connector.integer("id")?,
            direction: connector.point("direction")?,
            system: connector.reference("system"),
            connected: connector.references("connected").into_iter().zip(ids).collect(),
        })
    };
    record.body().into_iter().flat_map(|body| body.items("connectors")).filter_map(connector).collect()
}

/// A value of the part catalogue or of the connection, such as a diameter.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub parameter: String,
    pub caption: String,
    pub unit: String,
    pub value: AecValue,
}

/// The properties of an object. Those of its part are in the style.
pub fn properties(record: &AecRecord) -> Vec<Property> {
    let property = |property: &AecRecord| {
        Some(Property {
            parameter: property.text("parameter")?.to_string(),
            caption: property.text("caption")?.to_string(),
            unit: property.text("unit")?.to_string(),
            value: property.get("value")?.clone(),
        })
    };
    let list = |body: &AecRecord| body.object("properties").or_else(|| body.object("parameters")).cloned();
    record.body().and_then(list).iter().flat_map(|list| list.items("properties")).filter_map(property).collect()
}

/// A cross-section around the axis of a segment: x across, y up.
#[derive(Debug, Clone, PartialEq)]
pub enum Section {
    Circle { radius: f64 },
    /// Corners with the bulge of the side that follows each.
    Ring(Vec<(Vector2, f64)>),
}

impl Section {
    /// The outer ring of a stored profile, moved so that its middle is on the
    /// axis.
    fn of(profile: &AecRecord) -> Option<Self> {
        let ring = profile.items("rings").next()?;
        let mut corners: Vec<(Vector2, f64)> = Vec::new();
        let mut corner_x = 0.0;
        for field in &ring.fields {
            match (field.name.as_str(), &field.value) {
                ("vertex_x", AecValue::Real(x)) => corner_x = *x,
                ("vertex_y", AecValue::Real(y)) => corners.push((Vector2::new(corner_x, *y), 0.0)),
                ("bulge", AecValue::Real(bulge)) => corners.last_mut()?.1 = *bulge,
                _ => {}
            }
        }
        // One side that is a whole circle has its radius in place of a bulge.
        if let [(_, radius)] = corners[..] {
            return Some(Section::Circle { radius });
        }
        let middle = |axis: fn(&Vector2) -> f64| {
            let (low, high) = corners
                .iter()
                .fold((f64::MAX, f64::MIN), |(low, high), (corner, _)| (low.min(axis(corner)), high.max(axis(corner))));
            (low + high) / 2.0
        };
        let middle = Vector2::new(middle(|corner| corner.x), middle(|corner| corner.y));
        corners.iter_mut().for_each(|(corner, _)| *corner = *corner - middle);
        Some(Section::Ring(corners))
    }
}

/// A piece of the axis of a segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Guide {
    Line { start: Vector3, direction: Vector3, length: f64 },
    /// From `start_direction` by `sweep` radians around `normal`.
    Arc { center: Vector3, start_direction: Vector3, normal: Vector3, radius: f64, sweep: f64 },
}

impl Guide {
    fn of(record: &AecRecord) -> Option<Self> {
        Some(match record.class_name.as_str() {
            "AecbGeGuideLineSeg3d" => Guide::Line {
                start: record.point("start")?,
                direction: record.point("direction")?,
                length: record.real("length")?,
            },
            "AecbGeGuideCircleArc3d" => Guide::Arc {
                center: record.point("center")?,
                start_direction: record.point("start_direction")?,
                normal: record.point("normal")?,
                radius: record.real("radius")?,
                sweep: record.real("sweep")?,
            },
            _ => return None,
        })
    }
}

/// A section swept along an axis, in the axes of the object that has it. The
/// segment keeps an origin and axes of its own; they do not move it.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub guides: Vec<Guide>,
    pub section: Option<Section>,
    /// The section at the end, when it is another one.
    pub end_section: Option<Section>,
}

impl Segment {
    fn of(record: &AecRecord) -> Option<Self> {
        Some(Self {
            guides: record.items("guides").map(Guide::of).collect::<Option<_>>()?,
            section: record.object("start_profile").and_then(Section::of),
            end_section: record.object("end_profile").and_then(Section::of),
        })
    }

    fn all(record: &AecRecord) -> Option<Vec<Self>> {
        record.items("segments").map(Self::of).collect()
    }
}

/// A straight duct, pipe, conduit or cable tray.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// The run starts at the origin and goes along the x axis.
    pub frame: Frame,
    pub length: f64,
    /// Width along the y axis, height along the z axis. `None` for a run that
    /// is not sized by a ring; its size is then in its [`properties`].
    pub section: Option<Section>,
    pub insulation_thickness: f64,
    pub lining_thickness: f64,
    pub style: Option<Handle>,
}

impl Run {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = body(record, &["AecbDbDuct", "AecbDbPipe", "AecbDbConduit", "AecbDbCableTray"])?;
        let segment = Segment::of(body.object("segment")?)?;
        let [Guide::Line { length, .. }] = segment.guides[..] else {
            return None;
        };
        Some(Self {
            frame: Frame::of(body)?,
            length,
            section: segment.section,
            insulation_thickness: body.real("insulation_thickness")?,
            lining_thickness: body.real("lining_thickness")?,
            style: body.reference("style"),
        })
    }

    pub fn start(&self) -> Vector3 {
        self.frame.origin
    }

    pub fn end(&self) -> Vector3 {
        self.frame.origin + self.frame.x_axis * self.length
    }
}

/// A flexible duct or pipe.
#[derive(Debug, Clone, PartialEq)]
pub struct FlexRun {
    pub frame: Frame,
    /// One after the other, in the axes of the frame. Only the first has a
    /// section.
    pub segments: Vec<Segment>,
    pub style: Option<Handle>,
}

impl FlexRun {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = body(record, &["AecbDbDuctFlex", "AecbDbPipeFlex"])?;
        Some(Self { frame: Frame::of(body)?, segments: Segment::all(body)?, style: body.reference("style") })
    }
}

/// A fitting of ducts, pipes, conduits or cable trays. Its axes may be left
/// handed.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitting {
    pub frame: Frame,
    /// The record with its [`FittingShape`].
    pub definition: Option<Handle>,
    /// Segments of its own; most have none and take those of the definition.
    pub segments: Vec<Segment>,
    pub style: Option<Handle>,
}

impl Fitting {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = body(
            record,
            &["AecbDbDuctFitting", "AecbDbPipeFitting", "AecbDbConduitFitting", "AecbDbCableTrayFitting"],
        )?;
        Some(Self {
            frame: Frame::of(body)?,
            definition: body.reference("fitting_definition"),
            segments: Segment::all(body)?,
            style: body.reference("style"),
        })
    }
}

/// What the fittings of one size look like (`AecbDbFittingDef`), in the axes
/// of the fitting.
#[derive(Debug, Clone, PartialEq)]
pub struct FittingShape {
    pub segments: Vec<Segment>,
    pub style: Option<Handle>,
}

impl FittingShape {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = body(record, &["AecbDbFittingDef"])?;
        Some(Self { segments: Segment::all(body)?, style: body.reference("style") })
    }
}

/// A wire, drawn as lines and arcs without a section.
#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    pub frame: Frame,
    /// In the axes of the frame.
    pub guides: Vec<Guide>,
    /// The objects at its ends.
    pub start: Option<Handle>,
    pub end: Option<Handle>,
    pub style: Option<Handle>,
}

impl Wire {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = body(record, &["AecbDbWire"])?;
        Some(Self {
            frame: Frame::of(body)?,
            guides: Segment::all(body)?.into_iter().flat_map(|segment| segment.guides).collect(),
            start: body.reference("start"),
            end: body.reference("end"),
            style: body.reference("style"),
        })
    }
}

/// A pipe of a diagram or plumbing plan.
#[derive(Debug, Clone, PartialEq)]
pub struct SchematicPipe {
    pub frame: Frame,
    /// Start and end of every piece, in the axes of the frame.
    pub pieces: Vec<(Vector3, Vector3)>,
    /// 0 when no size is set.
    pub diameter: f64,
    pub elevation: f64,
    pub style: Option<Handle>,
}

impl SchematicPipe {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = body(record, &["AecbDbSchematicPipe"])?;
        let piece = |segment: &AecRecord| segment.point("start").zip(segment.point("end"));
        Some(Self {
            frame: Frame::of(body)?,
            pieces: body.items("segments").map(piece).collect::<Option<_>>()?,
            diameter: body.real("diameter")?,
            elevation: body.real("elevation")?,
            style: body.reference("style"),
        })
    }
}

/// An object that its style draws with blocks: a device, panel, multi-view
/// part or fitting of a diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub frame: Frame,
    /// The record with its [`PartStyle`].
    pub style: Option<Handle>,
    /// Height of a device, panel or diagram fitting, kept beside the frame.
    pub elevation: Option<f64>,
}

impl Part {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = body(record, &["AecbDbDevice", "AecbDbPanel", "AecbDbMvPart", "AecbDbSchematicPipeFitting"])?;
        Some(Self { frame: Frame::of(body)?, style: body.reference("style"), elevation: body.real("elevation") })
    }
}

/// The blocks and connectors of the [`Part`]s of one style.
#[derive(Debug, Clone, PartialEq)]
pub struct PartStyle {
    pub views: Vec<PartView>,
    pub connectors: Vec<StyleConnector>,
}

/// A block that shows a part in some views.
#[derive(Debug, Clone, PartialEq)]
pub struct PartView {
    pub name: String,
    pub block: Option<Handle>,
    pub block_name: String,
    /// The display representation the block belongs to.
    pub display_rep: Option<Handle>,
    /// The view directions it is for, a bit each.
    pub directions: i32,
    pub flags: i32,
    pub scale: Vector3,
    /// Drawing units to the unit of the block.
    pub unit_scale: f64,
}

/// A connector of a [`PartStyle`], in the axes of the part.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleConnector {
    pub id: i32,
    pub position: Vector3,
    pub direction: Vector3,
}

impl PartStyle {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = record.body()?;
        body.object("views")?;
        let view = |view: &AecRecord| {
            Some(PartView {
                name: view.text("view_name")?.to_string(),
                block: view.reference("block"),
                block_name: view.text("block_name")?.to_string(),
                display_rep: view.reference("display_rep"),
                directions: view.integer("directions")?,
                flags: view.integer("flags")?,
                scale: view.point("scale")?,
                unit_scale: view.real("unit_scale")?,
            })
        };
        let connector = |connector: &AecRecord| {
            Some(StyleConnector {
                id: connector.integer("id")?,
                position: connector.point("position")?,
                direction: connector.point("direction")?,
            })
        };
        Some(Self {
            views: body.items("views").map(view).collect::<Option<_>>()?,
            connectors: body.items("connectors").map(connector).collect::<Option<_>>()?,
        })
    }
}

/// A label on a run, wire or other curve (`AecbDbLabelCurve`).
#[derive(Debug, Clone, PartialEq)]
pub struct CurveLabel {
    pub curve: Option<Handle>,
    pub style: Option<Handle>,
    /// How far along the curve the label is repeated.
    pub distances: Vec<f64>,
}

impl CurveLabel {
    pub fn of(record: &AecRecord) -> Option<Self> {
        let body = body(record, &["AecbDbLabelCurve"])?;
        Some(Self {
            curve: body.reference("curve"),
            style: body.reference("style"),
            distances: body.items("anchors").map(|anchor| anchor.real("distance")).collect::<Option<_>>()?,
        })
    }
}
