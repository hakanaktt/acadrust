//! Plant toolset objects: what the fields of their records mean.
//!
//! Read a record with [`ToolsetEntity::native_record`] or
//! [`CadDocument::native_record`], then make the view of its class from it:
//! [`Pipe`], [`PlacedPart`], [`Connector`], [`Equipment`], [`SchematicLine`],
//! [`SchematicAsset`], [`Beam`], [`Plate`], [`Railing`], [`Ladder`],
//! [`Anchorage`], [`Grid`] and [`Dependencies`]. A view is a copy for reading;
//! to change a record, set its fields and write it back with
//! [`set_native_record`]. [`transform_record`] moves one.
//!
//! Sizes of pipes and steel are in drawing units. What a part looks like is in
//! its block, drawn in the axes of the part; the third axis is `z × x`.
//!
//! [`ToolsetEntity::native_record`]: super::ToolsetEntity::native_record
//! [`CadDocument::native_record`]: crate::CadDocument::native_record
//! [`set_native_record`]: super::record::set_native_record

#[cfg(feature = "arch")]
mod build;
mod transform;

use super::record::AecRecord;
use crate::types::{Handle, Vector2, Vector3};

pub use super::record::Frame;
#[cfg(feature = "arch")]
pub(in crate::classes) use build::application;
#[cfg(feature = "arch")]
pub use build::{add_plant_objects, NewPlantObject, PlantBlock, PlantObject, SteelProfile};
pub use transform::transform_record;

/// A connection point of a part. In the record of the part it is in the axes
/// of the part, in [`Dependencies`] in world coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Port {
    pub name: String,
    pub position: Vector3,
    pub direction: Vector3,
    pub nominal_size: f64,
    pub unit: String,
    pub end_type: String,
}

impl Port {
    fn of(record: &AecRecord) -> Option<Self> {
        Some(Self {
            name: record.text("name")?.to_string(),
            position: record.point("position")?,
            direction: record.point("direction")?,
            nominal_size: record.real("nominal_size")?,
            unit: record.text("unit")?.to_string(),
            end_type: record.text("end_type")?.to_string(),
        })
    }

    fn all(record: &AecRecord) -> Option<Vec<Self>> {
        record.objects("port").map(Self::of).collect()
    }
}

/// A straight pipe (`AcPpDb3dPipe`).
#[derive(Debug, Clone, PartialEq)]
pub struct Pipe {
    pub start: Vector3,
    pub end: Vector3,
    /// Lengths cut off at the ends, where a fitting reaches into the pipe.
    pub start_cut: f64,
    pub end_cut: f64,
    pub radius: f64,
    /// Radius with insulation; 0 without.
    pub insulation_radius: f64,
    pub ports: Vec<Port>,
}

impl Pipe {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dPipe").then_some(())?;
        Some(Self {
            start: record.point("start")?,
            end: record.point("end")?,
            start_cut: record.real("start_cut")?,
            end_cut: record.real("end_cut")?,
            radius: record.real("radius")?,
            insulation_radius: record.real("insulation_radius")?,
            ports: Port::all(record)?,
        })
    }
}

/// A part that shows one block: a fitting, valve or flange
/// (`AcPpDb3dPipeInlineAsset`), a support (`AcPpDb3dSupport`) or an isometric
/// sphere (`AcPpDb3dIsoSphereSymbol`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedPart {
    pub origin: Vector3,
    pub x_axis: Vector3,
    pub z_axis: Vector3,
    pub block: Option<Handle>,
    /// Radius with insulation, of inline parts; 0 without.
    pub insulation_radius: f64,
    pub ports: Vec<Port>,
}

impl PlacedPart {
    pub fn of(record: &AecRecord) -> Option<Self> {
        matches!(
            record.class_name.as_str(),
            "AcPpDb3dPipeInlineAsset" | "AcPpDb3dSupport" | "AcPpDb3dIsoSphereSymbol"
        )
        .then_some(())?;
        Some(Self {
            origin: record.point("origin")?,
            x_axis: record.point("x_axis")?,
            z_axis: record.point("z_axis")?,
            block: record.reference("block"),
            insulation_radius: record.real("insulation_radius").unwrap_or(0.0),
            ports: Port::all(record)?,
        })
    }
}

/// What joins two parts: gasket and bolts, or a weld (`AcPpDb3dConnector`).
#[derive(Debug, Clone, PartialEq)]
pub struct Connector {
    pub origin: Vector3,
    pub x_axis: Vector3,
    pub z_axis: Vector3,
    pub sub_parts: Vec<SubPart>,
    /// Position and direction of the other side, for the joints that store it.
    pub joined: Option<(Vector3, Vector3)>,
    pub ports: Vec<Port>,
}

/// A piece of a [`Connector`].
#[derive(Debug, Clone, PartialEq)]
pub struct SubPart {
    /// The class: `AcPpDb3dBlockSubPart`, `AcPpDb3dBoltSetSubPart`,
    /// `AcPpDb3dWeldSubPart` or `AcPpDb3dJointMarkerSubPart`.
    pub class_name: String,
    /// The block of a block sub-part and its place.
    pub block: Option<(Handle, BlockPlace)>,
}

/// Places a block in the axes of a part: three rows of four, the last column
/// being the position.
pub type BlockPlace = [[f64; 4]; 3];

fn block_place(record: &AecRecord) -> Option<BlockPlace> {
    let mut values = record.reals("transform").into_iter();
    let mut place = BlockPlace::default();
    for value in place.iter_mut().flatten() {
        *value = values.next()?;
    }
    Some(place)
}

impl Connector {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dConnector").then_some(())?;
        let sub_part = |part: &AecRecord| SubPart {
            class_name: part.class_name.clone(),
            block: part.reference("block").zip(block_place(part)),
        };
        Some(Self {
            origin: record.point("origin")?,
            x_axis: record.point("x_axis")?,
            z_axis: record.point("z_axis")?,
            sub_parts: record.objects("part").map(sub_part).collect(),
            joined: record.point("joined_position").zip(record.point("joined_direction")),
            ports: Port::all(record)?,
        })
    }
}

/// A piece of equipment (`AcPpDb3dEquipment`). Its axes may be longer than 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Equipment {
    pub origin: Vector3,
    pub x_axis: Vector3,
    pub z_axis: Vector3,
    pub block: Option<Handle>,
    pub nozzles: Vec<Nozzle>,
    pub ports: Vec<Port>,
}

/// A nozzle of an [`Equipment`].
#[derive(Debug, Clone, PartialEq)]
pub struct Nozzle {
    pub index: i32,
    pub block: Option<Handle>,
    pub place: BlockPlace,
}

impl Equipment {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dEquipment").then_some(())?;
        let nozzle = |nozzle: &AecRecord| {
            Some(Nozzle {
                index: nozzle.integer("index")?,
                block: nozzle.reference("block"),
                place: block_place(nozzle)?,
            })
        };
        Some(Self {
            origin: record.point("origin")?,
            x_axis: record.point("x_axis")?,
            z_axis: record.point("z_axis")?,
            block: record.reference("block"),
            nozzles: record.objects("nozzle").map(nozzle).collect::<Option<_>>()?,
            ports: Port::all(record)?,
        })
    }
}

/// A line of a diagram (`AcPpLineSegment`).
#[derive(Debug, Clone, PartialEq)]
pub struct SchematicLine {
    pub vertices: Vec<Vector3>,
    /// What sits on the line, each between two points where the line is broken.
    pub items: Vec<LineItem>,
    /// The gaps where other lines cross.
    pub gaps: Vec<LineItem>,
    pub class: String,
    pub tag: String,
    pub style: Option<Handle>,
    pub start_item: Option<Handle>,
    pub end_item: Option<Handle>,
}

/// An asset on a [`SchematicLine`], or a line that crosses it.
#[derive(Debug, Clone, PartialEq)]
pub struct LineItem {
    pub item: Option<Handle>,
    pub from: Vector3,
    pub to: Vector3,
}

impl SchematicLine {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpLineSegment").then_some(())?;
        let items = |list: &str, item: &str| {
            let item = |record: &AecRecord| {
                Some(LineItem {
                    item: record.reference(item),
                    from: record.point("from")?,
                    to: record.point("to")?,
                })
            };
            record.objects(list).map(item).collect::<Option<Vec<_>>>()
        };
        Some(Self {
            vertices: record.points("vertex"),
            items: items("inline_item", "item")?,
            gaps: items("crossing", "line")?,
            class: record.text("class")?.to_string(),
            tag: record.text("tag")?.to_string(),
            style: record.reference("style"),
            start_item: record.reference("start_item"),
            end_item: record.reference("end_item"),
        })
    }
}

/// An asset of a diagram (`AcPpAsset`, `AcPpDynamicAsset`) or an off-page
/// connector (`AcPpDynamicOffPage`).
#[derive(Debug, Clone, PartialEq)]
pub struct SchematicAsset {
    pub position: Vector3,
    pub x_axis: Vector3,
    pub normal: Vector3,
    pub scale: Vector3,
    pub block: Option<Handle>,
    pub style: Option<Handle>,
    pub class: String,
    pub tag: String,
    /// The [`SchematicLine`]s at the asset.
    pub lines: Vec<Handle>,
}

impl SchematicAsset {
    pub fn of(record: &AecRecord) -> Option<Self> {
        matches!(record.class_name.as_str(), "AcPpAsset" | "AcPpDynamicAsset" | "AcPpDynamicOffPage")
            .then_some(())?;
        Some(Self {
            position: record.point("position")?,
            x_axis: record.point("x_axis")?,
            normal: record.point("normal")?,
            scale: Vector3::new(record.real("scale_x")?, record.real("scale_y")?, record.real("scale_z")?),
            block: record.reference("block"),
            style: record.reference("style"),
            class: record.text("class")?.to_string(),
            tag: record.text("tag")?.to_string(),
            lines: record.references("line"),
        })
    }
}

fn frame(record: &AecRecord, name: &str) -> Option<Frame> {
    Frame::of(record.object(name)?)
}

/// A steel profile and the frame it is swept along: the profile is in the x
/// and y axes, the sweep goes along z.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub frame: Frame,
    /// 1 wide flange, 4 pipe or round bar, 5 flat or rectangle; -1 an outline.
    pub kind: i32,
    /// Sizes in the order of the kind, in the unit of the catalogue.
    pub sizes: Vec<f64>,
    /// Drawing units to the unit of the catalogue.
    pub unit_scale: f64,
    /// About z, in radians.
    pub rotation: f64,
    /// Of the profile from the origin of the frame.
    pub offset: Vector3,
    pub name: String,
    pub family: String,
    pub material: String,
}

impl Shape {
    fn named(record: &AecRecord, name: &str) -> Option<Self> {
        let shape = record.object(name)?;
        let profile = shape.object("profile")?;
        Some(Self {
            frame: frame(shape, "frame")?,
            kind: shape.integer("kind")?,
            sizes: profile.reals("size"),
            unit_scale: profile.real("unit_scale")?,
            rotation: profile.real("rotation")?,
            offset: profile.point("offset")?,
            name: profile.text("name")?.to_string(),
            family: profile.text("family")?.to_string(),
            material: profile.text("material")?.to_string(),
        })
    }

    /// The corners of an outline of straight lines, the first one again at the
    /// end when it is closed.
    fn outline(&self) -> Option<Vec<Vector2>> {
        let corner = |(index, corner): (usize, &[f64])| match corner {
            [step, x, y] if *step == f64::from(u8::from(index > 0)) => Some(Vector2::new(*x, *y)),
            _ => None,
        };
        (self.kind == -1).then_some(())?;
        self.sizes.chunks(3).enumerate().map(corner).collect()
    }
}

/// A beam, column or brace (`AcPpDb3dStructureMember`).
#[derive(Debug, Clone, PartialEq)]
pub struct Beam {
    pub start: Vector3,
    pub end: Vector3,
    /// The cuts at the ends.
    pub start_frame: Frame,
    pub end_frame: Frame,
    pub shape: Shape,
}

impl Beam {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dStructureMember").then_some(())?;
        Some(Self {
            start: record.point("start")?,
            end: record.point("end")?,
            start_frame: frame(record, "start_frame")?,
            end_frame: frame(record, "end_frame")?,
            shape: Shape::named(record, "shape")?,
        })
    }
}

/// A plate (`AcPpDb3dStructurePlate`) or grating (`AcPpDb3dStructureGrating`).
#[derive(Debug, Clone, PartialEq)]
pub struct Plate {
    /// Its two faces.
    pub bottom: Frame,
    pub top: Frame,
    /// Corners in the x and y axes of the faces, the first one again at the
    /// end. `None` when the outline is not made of straight lines.
    pub outline: Option<Vec<Vector2>>,
    pub name: String,
    /// The hatch pattern of a grating.
    pub pattern: Option<String>,
}

impl Plate {
    pub fn of(record: &AecRecord) -> Option<Self> {
        matches!(record.class_name.as_str(), "AcPpDb3dStructurePlate" | "AcPpDb3dStructureGrating").then_some(())?;
        Some(Self {
            bottom: frame(record, "bottom")?,
            top: frame(record, "top")?,
            outline: Shape::named(record, "shape")?.outline(),
            name: record.text("name")?.to_string(),
            pattern: record.text("pattern").map(str::to_string),
        })
    }
}

/// A railing (`AcPpDb3dStructureRailing`).
#[derive(Debug, Clone, PartialEq)]
pub struct Railing {
    pub start: Frame,
    pub end: Frame,
    pub length: f64,
    pub height: f64,
    pub middle_height: f64,
    pub post_spacing: f64,
    /// Distances of the posts along the railing, as text.
    pub post_positions: String,
    pub post: Shape,
    pub handrail: Shape,
    pub middle_rail: Shape,
    pub toe_plate: Shape,
}

impl Railing {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dStructureRailing").then_some(())?;
        Some(Self {
            start: frame(record, "start_frame")?,
            end: frame(record, "end_frame")?,
            length: record.real("length")?,
            height: record.real("height")?,
            middle_height: record.real("middle_height")?,
            post_spacing: record.real("post_spacing")?,
            post_positions: record.text("post_positions")?.to_string(),
            post: Shape::named(record, "post")?,
            handrail: Shape::named(record, "handrail")?,
            middle_rail: Shape::named(record, "middle_rail")?,
            toe_plate: Shape::named(record, "toe_plate")?,
        })
    }
}

/// A ladder (`AcPpDb3dStructureLadder`). Its shapes are in its own frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Ladder {
    pub frame: Frame,
    pub length: f64,
    pub width: f64,
    pub rail: Shape,
    pub rung: Shape,
}

impl Ladder {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dStructureLadder").then_some(())?;
        Some(Self {
            frame: frame(record, "frame")?,
            length: record.real("length")?,
            width: record.real("width")?,
            rail: Shape::named(record, "rail")?,
            rung: Shape::named(record, "rung")?,
        })
    }
}

/// A footing (`AcPpDb3dStructureAnchorage`).
#[derive(Debug, Clone, PartialEq)]
pub struct Anchorage {
    pub frame: Frame,
    pub length: f64,
    pub width: f64,
    pub depth: f64,
}

impl Anchorage {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dStructureAnchorage").then_some(())?;
        Some(Self {
            frame: Frame::of(record)?,
            length: record.real("length")?,
            width: record.real("width")?,
            depth: record.real("depth")?,
        })
    }
}

/// A structural grid (`AcPpDb3dStructureGrid`). Positions and names of its
/// lines are lists in one text each.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub frame: Frame,
    pub name: String,
    pub text_height: f64,
    /// Names and positions along x, y and z.
    pub axes: [(String, String); 3],
}

impl Grid {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dStructureGrid").then_some(())?;
        let axis = |labels: &str, values: &str| {
            Some((record.text(labels)?.to_string(), record.text(values)?.to_string()))
        };
        Some(Self {
            frame: Frame::of(record)?,
            name: record.text("name")?.to_string(),
            text_height: record.real("text_height")?,
            axes: [
                axis("x_labels", "x_values")?,
                axis("y_labels", "y_values")?,
                axis("z_labels", "z_values")?,
            ],
        })
    }
}

/// Which parts are joined, with the ports they meet at
/// (`AcPpDb3dDependencyBody`).
#[derive(Debug, Clone, PartialEq)]
pub struct Dependencies {
    pub joints: Vec<Joint>,
}

/// Two parts and the name of the port of each.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub part: Option<Handle>,
    pub port: String,
    pub other: Option<Handle>,
    pub other_port: String,
}

impl Dependencies {
    pub fn of(record: &AecRecord) -> Option<Self> {
        (record.class_name == "AcPpDb3dDependencyBody").then_some(())?;
        let joint = |joint: &AecRecord| {
            let port = |side: &str| Some(joint.object(side)?.object("port")?.text("name")?.to_string());
            Some(Joint {
                part: joint.reference("part"),
                port: port("here")?,
                other: joint.reference("other"),
                other_port: port("there")?,
            })
        };
        Some(Self { joints: record.objects("connection").map(joint).collect::<Option<_>>()? })
    }
}
