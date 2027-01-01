//! New Arch objects in an open drawing, as complete native records.
//!
//! [`add_arch_objects`] writes each object with the style, material and layer
//! it needs. What the drawing already has is used; what it lacks is added as
//! `Standard`, with the sizes of a metric drawing.
//!
//! Walls, doors, windows, openings, stairs and all styles follow records that
//! were read to their last bit. The other objects follow the published
//! description of their classes (see [`record`](crate::classes::aec::record)),
//! no record of them was at hand to compare with.

use super::create::ensure_layer;
use crate::classes::aec::property_set::{ensure_named_dictionary, entry, list, named_dictionary};
use crate::classes::aec::record::{add_native_entities, add_native_objects, from_text, NewObject};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::{Handle, Vector2, Vector3};
use crate::CadDocument;
use std::fmt::Write as _;

/// Where an object stands: its origin and its three unit directions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArchPlace {
    pub origin: Vector3,
    pub x_axis: Vector3,
    pub y_axis: Vector3,
    pub z_axis: Vector3,
}

/// The place of an opening in the wall that holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallSeat {
    pub wall: Handle,
    /// From the start of the wall to the nearer edge of the opening.
    pub along: f64,
    pub sill: f64,
    /// Whether the opening runs against the wall.
    pub reversed: bool,
    /// Whether its depth runs against the left side of the wall.
    pub flipped: bool,
}

/// What an opening is filled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningFill {
    Nothing,
    Door,
    Window,
    /// A window that goes round the corner at its end.
    CornerWindow,
    /// A framed grid of doors and windows.
    Assembly,
}

/// The use of a structural member. Its X axis runs along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberUse {
    Column,
    Beam,
    Brace,
}

/// The form of a mass element and its sizes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MassForm {
    Box { width: f64, depth: f64, height: f64 },
    Pyramid { width: f64, depth: f64, height: f64 },
    RightTriangle { width: f64, depth: f64, height: f64 },
    IsoscelesTriangle { width: f64, depth: f64, height: f64 },
    Gable { width: f64, depth: f64, height: f64, rise: f64 },
    Arch { width: f64, depth: f64, radius: f64, height: f64 },
    BarrelVault { radius: f64, width: f64 },
    Cylinder { radius: f64, height: f64 },
    Cone { radius: f64, height: f64 },
    Dome { radius: f64 },
    Sphere { radius: f64 },
}

/// A new object. Lengths are in drawing units, outlines lie in the XY plane
/// of its [`ArchPlace`].
#[derive(Debug, Clone, PartialEq)]
pub enum ArchObject {
    Wall { length: f64, width: f64, height: f64 },
    Opening { fill: OpeningFill, width: f64, height: f64, seat: Option<WallSeat> },
    CurtainWall { length: f64, height: f64 },
    CurtainWallUnit { width: f64, height: f64 },
    /// One straight flight along X, its middle on the X axis.
    Stair { width: f64, height: f64, tread: f64, risers: i32 },
    Railing { path: Vec<Vector2> },
    Slab { outline: Vec<Vector2>, thickness: f64 },
    RoofSlab { outline: Vec<Vector2>, thickness: f64 },
    /// A roof that rises from every edge at `slope` radians. `plate` is the
    /// height of the edges, `overhang` how far it reaches past them.
    Roof { outline: Vec<Vector2>, thickness: f64, slope: f64, plate: f64, overhang: f64 },
    Space { outline: Vec<Vector2>, height: f64, name: String },
    Zone { name: String, spaces: Vec<Handle> },
    /// `x` and `y` are the distances of the lines from the origin.
    ColumnGrid { x: Vec<f64>, y: Vec<f64> },
    CeilingGrid { x: Vec<f64>, y: Vec<f64> },
    Member { length: f64, role: MemberUse },
    Mass(MassForm),
}

impl ArchObject {
    /// DXF name, standard layer and style dictionary of the object.
    fn class(&self) -> (&'static str, &'static str, Option<&'static str>) {
        match self {
            Self::Wall { .. } => ("AEC_WALL", "A-Wall", Some("AEC_WALL_STYLES")),
            Self::Opening { fill, .. } => match fill {
                OpeningFill::Nothing => ("AEC_OPENING", "A-Wall-Open", None),
                OpeningFill::Door => ("AEC_DOOR", "A-Door", Some("AEC_DOOR_STYLES")),
                OpeningFill::Window | OpeningFill::CornerWindow => ("AEC_WINDOW", "A-Glaz", Some("AEC_WINDOW_STYLES")),
                OpeningFill::Assembly => ("AEC_WINDOW_ASSEMBLY", "A-Glaz-Assm", Some("AEC_WINDOW_ASSEMBLY_STYLES")),
            },
            Self::CurtainWall { .. } => ("AEC_CURTAIN_WALL_LAYOUT", "A-Glaz-Curt", Some("AEC_CURTAIN_WALL_LAYOUT_STYLES")),
            Self::CurtainWallUnit { .. } => ("AEC_CURTAIN_WALL_UNIT", "A-Glaz-Curt", Some("AEC_CURTAIN_WALL_UNIT_STYLES")),
            Self::Stair { .. } => ("AEC_STAIR", "A-Flor-Strs", Some("AEC_STAIR_STYLES")),
            Self::Railing { .. } => ("AEC_RAILING", "A-Flor-Hral", Some("AEC_RAILING_STYLES")),
            Self::Slab { .. } => ("AEC_SLAB", "A-Slab", Some("AEC_SLAB_STYLES")),
            Self::RoofSlab { .. } => ("AEC_ROOFSLAB", "A-Roof-Slab", Some("AEC_ROOFSLAB_STYLES")),
            Self::Roof { .. } => ("AEC_ROOF", "A-Roof", None),
            Self::Space { .. } => ("AEC_SPACE", "A-Area-Spce", Some("AEC_SPACE_STYLES")),
            Self::Zone { .. } => ("AEC_ZONE", "A-Area-Spce", Some("AEC_ZONE_STYLES")),
            Self::ColumnGrid { .. } => ("AEC_COLUMN_GRID", "S-Grid", None),
            Self::CeilingGrid { .. } => ("AEC_CEILING_GRID", "A-Clng-Grid", None),
            Self::Member { role: MemberUse::Column, .. } => ("AECS_MEMBER", "S-Cols", Some("AEC_STRUCTURALMEMBER_STYLES")),
            Self::Member { .. } => ("AECS_MEMBER", "S-Beam", Some("AEC_STRUCTURALMEMBER_STYLES")),
            Self::Mass(_) => ("AEC_MASS_ELEM", "A-Mass", Some("AEC_MASS_ELEM_STYLES")),
        }
    }

    /// The dictionary that lists the styles of such objects, `None` for the
    /// kinds without styles.
    pub fn style_dictionary(&self) -> Option<&'static str> {
        self.class().2
    }
}

/// An object to add. Without a `style` it takes `Standard`, or the first one
/// the drawing lists.
#[derive(Debug, Clone, PartialEq)]
pub struct NewArchObject {
    pub object: ArchObject,
    pub place: ArchPlace,
    pub style: Option<Handle>,
    /// A braced GUID, new for every object.
    pub identifier: String,
}

/// The style `object` takes when none is given, added when the drawing has
/// none. `None` for the kinds without styles.
pub fn standard_style(document: &mut CadDocument, metre: f64, object: &ArchObject) -> Result<Option<Handle>, DxfError> {
    object.style_dictionary().map(|dictionary| standard(document, metre, dictionary)).transpose()
}

/// Adds `new` to model space or to `owner` and returns their handles: all of
/// them, or none when one cannot be written.
///
/// `metre` is the number of drawing units to the metre. For drawings from
/// AC1024 on.
pub fn add_arch_objects(
    document: &mut CadDocument,
    metre: f64,
    owner: Option<Handle>,
    new: &[NewArchObject],
) -> Result<Vec<Handle>, DxfError> {
    if !metre.is_finite() || metre <= 0.0 {
        return Err(invalid("the drawing unit must have a length"));
    }
    if document.version < crate::types::DxfVersion::AC1024 {
        return Err(invalid("an object of this class needs a drawing of version AC1024 or later"));
    }
    let mut commons = Vec::with_capacity(new.len());
    let (mut openings, mut held) = (Vec::new(), Vec::new());
    for (index, new) in new.iter().enumerate() {
        let (_, layer, dictionary) = new.object.class();
        let style = match (new.style, dictionary) {
            (Some(style), _) => style,
            (None, Some(dictionary)) => standard(document, metre, dictionary)?,
            (None, None) => Handle::NULL,
        };
        let (layer, layer_handle) = ensure_layer(document, layer)?;
        let mut common = EntityCommon::new();
        common.handle = document.allocate_handle();
        common.owner_handle = owner.unwrap_or(document.header.model_space_block_handle);
        common.layer = layer;
        common.layer_handle = Some(layer_handle);
        if let ArchObject::Opening { fill, seat: Some(seat), .. } = &new.object {
            openings.push(index);
            held.push(anchor(*fill, *seat, common.handle, metre)?);
        }
        commons.push((common, style));
    }
    let material = standard(document, metre, MATERIALS)?;
    let group = standard_if(document, "AEC_CLEANUP_GROUP_DEFS");
    let winder = named_dictionary(document, "AEC_STAIR_WINDER_STYLES").and_then(|listed| listed.entries.first()).map(|(_, handle)| *handle);
    let mass = standard_if(document, "AEC_MASS_ELEM_STYLES");
    let others = Others { material, group, winder: winder.unwrap_or(Handle::NULL), mass };
    let anchors = add_native_objects(document, &held)?;
    let entities = new.iter().zip(commons).enumerate().map(|(index, (new, (common, style)))| {
        let anchor = openings.iter().position(|opening| *opening == index).and_then(|at| anchors.get(at));
        let dxf_name = new.object.class().0;
        let text = entity_text(new, style, anchor.copied().unwrap_or(Handle::NULL), &others)?;
        let cpp = super::cpp_class_name(dxf_name).ok_or_else(|| invalid("no class for this object"))?;
        Ok((dxf_name, common, from_text(cpp, &text, metre)?))
    });
    let added = entities.collect::<Result<Vec<_>, DxfError>>().and_then(|entities| add_native_entities(document, entities));
    if added.is_err() {
        for anchor in anchors {
            document.objects.remove(&anchor);
        }
    }
    added
}

/// What objects refer to besides their own style.
struct Others {
    material: Handle,
    group: Handle,
    winder: Handle,
    mass: Handle,
}

fn standard_if(document: &CadDocument, dictionary: &str) -> Handle {
    let listed = named_dictionary(document, dictionary);
    let known = listed.and_then(|listed| entry(listed, "Standard").or_else(|| Some(listed.entries.first()?.1)));
    known.unwrap_or(Handle::NULL)
}

/// The object that holds the opening `owner` in its wall.
fn anchor(fill: OpeningFill, seat: WallSeat, owner: Handle, metre: f64) -> Result<NewObject, DxfError> {
    let (dxf_name, class) = match fill {
        OpeningFill::Assembly => ("AEC_ANCHOR_WINASSEMBLY_TO_WALL", "AnchorWinAssemblyToWall"),
        _ => ("AEC_ANCHOR_OPENINGBASE_TO_WALL", "AnchorOpeningBaseToWall"),
    };
    let WallSeat { wall, along, sill, reversed, flipped } = seat;
    let opposite = i16::from(reversed) + 2 * i16::from(flipped);
    let wall = wall.value();
    let text = format!("(AecImp{class} 1 0 @{wall}/4 @0 5 ({along} 0 1) (0 0 0) ({sill} 2 0) {opposite} 0 0) -");
    Ok(NewObject { dxf_name, owner, record: from_text(&format!("AecDb{class}"), &text, metre)? })
}

/// A member style whose section is `outline`, listed as `name`.
pub fn add_member_style(
    document: &mut CadDocument,
    metre: f64,
    name: &str,
    outline: &[Vector2],
) -> Result<Handle, DxfError> {
    if outline.len() < 3 {
        return Err(invalid("a section needs three corners"));
    }
    let material = standard(document, metre, MATERIALS)?;
    let shape = add_style(document, metre, NODE_SHAPES, name, &node_shape(outline))?;
    add_style(document, metre, "AEC_STRUCTURALMEMBER_STYLES", name, &member_style(shape, material))
}

const MATERIALS: &str = "AEC_MATERIAL_DEFS";
const NODE_SHAPES: &str = "AECS_MEMBER_NODE_SHAPE";
/// Objects of a style do not bound spaces, or do.
const NO_BOUND: &str = "[(AecOverrideCanBoundSpaces 0)]";
const BOUND: &str = "[(AecOverrideCanBoundSpaces 1)]";

/// The style a new object takes from `dictionary`, added when there is none.
fn standard(document: &mut CadDocument, metre: f64, dictionary: &str) -> Result<Handle, DxfError> {
    let known = standard_if(document, dictionary);
    if !known.is_null() {
        return Ok(known);
    }
    let material = if dictionary == MATERIALS { Handle::NULL } else { standard(document, metre, MATERIALS)? };
    let m = format!("@{}", material.value());
    let mut other = |name: &str| standard(document, metre, name).map(|handle| format!("@{}", handle.value()));
    let text = match dictionary {
        MATERIALS => r#"(AecImpMaterialDef "" - 0 0) -"#.to_string(),
        "AEC_ENDCAP_STYLES" => format!(
            r#"(AecImpEndcapStyle "" - 0 0 [(AecGePolyline2d {})] 1 8 8 0) -"#,
            curve(&[Vector2::new(0.0, 0.0), Vector2::new(0.0, 1.0)], false, |_| SEGMENT.into())
        ),
        "AEC_OPENING_ENDCAP_STYLES" => {
            let cap = other("AEC_ENDCAP_STYLES")?;
            format!(r#"(AecImpOpeningEndcapStyle "" - 0 {cap} {cap} {cap} {cap}) -"#)
        }
        "AEC_CLEANUP_GROUP_DEFS" => r#"(AecImpCleanupGroupDef "" - 0 2) -"#.to_string(),
        "AEC_WALL_STYLES" => {
            let (cap, frame) = (other("AEC_ENDCAP_STYLES")?, other("AEC_OPENING_ENDCAP_STYLES")?);
            let group = other("AEC_CLEANUP_GROUP_DEFS")?;
            format!(
                r#"(AecImpWallStyle "" - 0 {cap} {frame} {frame} {frame} {frame} {m} [(AecWallStyleComp "Unnamed" 1
                (AecWallStyleCompPos (0 3) (0 2) (0 0 0 1) (0 -0.5 3 1)) 100 {m} 1 5)] 0 0.2m 3m 0 0 0 1 {group} 3 1 0) {NO_BOUND}"#
            )
        }
        "AEC_DOOR_STYLES" => format!(
            r#"(AecImpDoorStyle "" - 0 1 0.05m 0.12m 0.01m 0.03m 0.05m 1 0 @0 {m} {m} {m} {m} {m} 0.01m) {NO_BOUND}"#
        ),
        "AEC_WINDOW_STYLES" => format!(
            r#"(AecImpWindowStyle "" - 0 1 0.05m 0.12m 0.05m 0.05m 0.01m 1 0 @0 {m} {m} {m} {m} 0 1 0) {NO_BOUND}"#
        ),
        "AEC_WINDOW_ASSEMBLY_STYLES" => format!(
            "(AecImpWindowAssemblyStyle {} 1.5m 3m 0.05m 0 0 @0) {NO_BOUND}",
            one_grid(&m, r#"(AecGeNestedGridDivisionRepeat 1 1 0 0 "Default Division" 0.6m 516)"#)
        ),
        "AEC_CURTAIN_WALL_UNIT_STYLES" => format!(
            "(AecImpCurtainWallUnitStyle {}) {NO_BOUND}",
            one_grid(
                &m,
                r#"(AecGeNestedGridDivisionManual 0 1 0 0 "Default Division"
                [(AecGeNestedGridDivisionManualEdgeDef 0 0.5m) (AecGeNestedGridDivisionManualEdgeDef 2 0.4m)])"#
            )
        ),
        "AEC_CURTAIN_WALL_LAYOUT_STYLES" => format!(
            r#"(AecImpCurtainWallLayoutStyle "" - 0
            (AecGeNestedGridDef [] [] []
                (AecGeNgCellAssignment (AecGeNestedGridDef [] [] []
                    (AecGeNgCellAssignment - - 2 3 "Default Infill Assignment")
                    (AecGeNgEdgeAssignment (AecIndexSpecifierBoundaryEdge 0) 2 4 0 "Default Frame Assignment")
                    (AecGeNgEdgeAssignment - 4 5 0 "Default Mullion Assignment") "Secondary Grid" 1)
                - 1 0 "Secondary Grid Assignment")
                (AecGeNgEdgeAssignment (AecIndexSpecifierBoundaryEdge 15) 1 4 0 "Default Frame Assignment")
                (AecGeNgEdgeAssignment - 3 5 0 "Default Mullion Assignment") "Primary Grid" 2)
            (AecGaComponentSet 6 [(AecGeNestedGridInfillArch "Default Infill" 3 0 0 {m} @0 0.01m 0)]
                [(AecGeNestedGridDivisionRepeat 1 1 0 0 "Vertical Division" 1m 539)
                 (AecGeNestedGridDivisionRepeat 0 2 0 0 "Horizontal Division" 3m 522)]
                [{}] [{}])
            3 5 [] [] [] [] [] 7.5m 0 0 0) {NO_BOUND}"#,
            edge("Default Frame", 4, 0.05, &m),
            edge("Default Mullion", 5, 0.03, &m)
        ),
        "AEC_STAIR_STYLES" => format!(
            r#"(AecImpStairStyle "" - 0 0.01m [] 6147 0.05m 0.05m 0.05m 0 0 0 0 0.59m 0.65m 2 1
            0.14m 0.18m 0.2m 0.25m 0.27m 0.37m 1 1 {m} {m} {m}) -"#
        ),
        "AEC_RAILING_STYLES" => {
            let mass = other("AEC_MASS_ELEM_STYLES")?;
            let (rails, baluster, post) = (rails(&m), upright("AecBaluster", 0.02, &m, &mass), upright("AecRailingPost", 0.1, &m, &mass));
            format!(
                r#"(AecImpRailingStyle "" - 0 954 1.07m 1.07m 0.07m 2 0.9m 0.9m 0.07m 3 0.1m 0.1m 0.12m 1 1.5m 0.12m 2
                {rails} {baluster} {post} {post} {EXTENSIONS} 0.07m 2 {post} {post}) -"#
            )
        }
        "AEC_SLABEDGE_STYLES" => format!(r#"(AecImpSlabEdgeStyle "" - 0 @0 @0 63 0 0 0 0 0.2m 0 {m} {m}) -"#),
        "AEC_ROOFSLABEDGE_STYLES" => format!(r#"(AecImpSlabEdgeStyle "" - 0 @0 @0 62 0 0 0 0 0.2m 0 {m} {m}) -"#),
        "AEC_SLAB_STYLES" | "AEC_ROOFSLAB_STYLES" => {
            let (edge, slope) = if dictionary == "AEC_SLAB_STYLES" {
                (other("AEC_SLABEDGE_STYLES")?, 0.0)
            } else {
                ("@0".into(), std::f64::consts::FRAC_PI_4)
            };
            format!(
                r#"(AecImpSlabStyle "" - 0 [(AecSlabStyleComp "Unnamed" (AecSlabStyleCompPos (0 0 0 1) (0 -1 3 1)) 100 {m})]
                {edge} @0 {slope} 0 0 0.2m 0 {m}) {NO_BOUND}"#
            )
        }
        "AEC_SPACE_STYLES" => {
            format!(
                r#"(AecImpSpaceStyle "" - 0 "Standard" 0 0 3m {} 0 {} 3m 0 100m 3m 0 100m 0 {m} {m} 0 @0 0) -"#,
                10.0 * metre * metre,
                1000.0 * metre * metre
            )
        }
        "AEC_ZONE_STYLES" => r#"(AecImpZoneStyle "" - 0 0 0 @0) -"#.to_string(),
        "AEC_MASS_ELEM_STYLES" => format!(r#"(AecImpMassElemStyle "" - 0 {m}) {BOUND}"#),
        NODE_SHAPES => {
            let half = 0.15 * metre;
            node_shape(&[
                Vector2::new(-half, -half),
                Vector2::new(half, -half),
                Vector2::new(half, half),
                Vector2::new(-half, half),
            ])
        }
        "AEC_STRUCTURALMEMBER_STYLES" => {
            let shape = standard(document, metre, NODE_SHAPES)?;
            member_style(shape, material)
        }
        _ => return Err(invalid("no such style dictionary")),
    };
    add_style(document, metre, dictionary, "Standard", &text)
}

/// Adds the style `text` describes to `dictionary`, in place of one that is
/// listed there as `name`.
fn add_style(document: &mut CadDocument, metre: f64, dictionary: &str, name: &str, text: &str) -> Result<Handle, DxfError> {
    let (_, dxf_name, class) = *STYLE_CLASSES
        .iter()
        .find(|(known, ..)| *known == dictionary)
        .ok_or_else(|| invalid("no such style dictionary"))?;
    let record = from_text(class, text, metre)?;
    let owner = ensure_named_dictionary(document, dictionary)?;
    let added = add_native_objects(document, &[NewObject { dxf_name, owner, record }])?;
    let handle = added.first().copied().ok_or_else(|| invalid("the style was not added"))?;
    list(document, owner, name, handle);
    Ok(handle)
}

/// Dictionary, DXF name and class of the styles.
const STYLE_CLASSES: &[(&str, &str, &str)] = &[
    (MATERIALS, "AEC_MATERIAL_DEF", "AecDbMaterialDef"),
    ("AEC_ENDCAP_STYLES", "AEC_ENDCAP_STYLE", "AecDbEndcapStyle"),
    ("AEC_OPENING_ENDCAP_STYLES", "AEC_FRAME_DEF", "AecDbOpeningEndcapStyle"),
    ("AEC_CLEANUP_GROUP_DEFS", "AEC_CLEANUP_GROUP_DEF", "AecDbCleanupGroupDef"),
    ("AEC_WALL_STYLES", "AEC_WALL_STYLE", "AecDbWallStyle"),
    ("AEC_DOOR_STYLES", "AEC_DOOR_STYLE", "AecDbDoorStyle"),
    ("AEC_WINDOW_STYLES", "AEC_WINDOW_STYLE", "AecDbWindowStyle"),
    ("AEC_WINDOW_ASSEMBLY_STYLES", "AEC_WINDOW_ASSEMBLY_STYLE", "AecDbWindowAssemblyStyle"),
    ("AEC_CURTAIN_WALL_LAYOUT_STYLES", "AEC_CURTAIN_WALL_LAYOUT_STYLE", "AecDbCurtainWallLayoutStyle"),
    ("AEC_CURTAIN_WALL_UNIT_STYLES", "AEC_CURTAIN_WALL_UNIT_STYLE", "AecDbCurtainWallUnitStyle"),
    ("AEC_STAIR_STYLES", "AEC_STAIR_STYLE", "AecDbStairStyle"),
    ("AEC_RAILING_STYLES", "AEC_RAILING_STYLE", "AecDbRailingStyle"),
    ("AEC_SLABEDGE_STYLES", "AEC_SLABEDGE_STYLE", "AecDbSlabEdgeStyle"),
    ("AEC_ROOFSLABEDGE_STYLES", "AEC_ROOFSLABEDGE_STYLE", "AecDbRoofSlabEdgeStyle"),
    ("AEC_SLAB_STYLES", "AEC_SLAB_STYLE", "AecDbSlabStyle"),
    ("AEC_ROOFSLAB_STYLES", "AEC_ROOFSLAB_STYLE", "AecDbRoofSlabStyle"),
    ("AEC_SPACE_STYLES", "AEC_SPACE_STYLES", "AecDbSpaceStyle"),
    ("AEC_ZONE_STYLES", "AEC_AECDBZONESTYLE", "AecDbZoneStyle"),
    ("AEC_MASS_ELEM_STYLES", "AEC_MASS_ELEM_STYLE", "AecDbMassElemStyle"),
    (NODE_SHAPES, "AECS_MEMBER_NODE_SHAPE", "AecsDbMemberNodeShape"),
    ("AEC_STRUCTURALMEMBER_STYLES", "AECS_MEMBER_STYLE", "AecsDbMemberStyle"),
];

/// A plain segment of a curve.
const SEGMENT: &str = "(AecGeSegment2d 8 0 -)";

/// The values of a curve through `points`, straight between them.
fn curve(points: &[Vector2], closed: bool, segment: impl Fn(usize) -> String) -> String {
    let count = if closed { points.len() } else { points.len().saturating_sub(1) };
    let mut text = format!("80 \"\" 80 {count}");
    for index in 0..count {
        text.push(' ');
        text.push_str(&segment(index));
    }
    write!(text, " 1 {}", i32::from(closed)).unwrap();
    for point in points.iter().take(count) {
        write!(text, " 1 {} {}", point.x, point.y).unwrap();
    }
    if let (false, Some(end)) = (closed, points.last()) {
        write!(text, " {} {}", end.x, end.y).unwrap();
    }
    text.push_str(" -");
    text
}

/// The values of a profile with one closed ring.
fn profile(outline: &[Vector2]) -> String {
    format!("[(AecGeRing {})] 1 -", curve(outline, true, |_| SEGMENT.into()))
}

fn edge(name: &str, number: i16, size: f64, material: &str) -> String {
    format!(r#"(AecGeNestedGridEdgeDef "{name}" {number} 0 {size}m {size}m 0 0 0 0 @0 0 {material})"#)
}

/// The values of a grid style with one division.
fn one_grid(material: &str, division: &str) -> String {
    format!(
        r#""" - 0
        (AecGeNestedGridDef [] [] [] (AecGeNgCellAssignment - - 1 2 "Default Infill Assignment")
            (AecGeNgEdgeAssignment (AecIndexSpecifierBoundaryEdge 15) 1 3 0 "Default Frame Assignment")
            (AecGeNgEdgeAssignment - 2 4 0 "Default Mullion Assignment") "Primary Grid" 1)
        (AecGaComponentSet 5 [(AecGeNestedGridInfillArch "Default Infill" 2 0 0 {material} @0 0.01m 0)] [{division}] [{}] [{}])
        2 3 [] [] [] [] []"#,
        edge("Default Frame", 3, 0.05, material),
        edge("Default Mullion", 4, 0.03, material)
    )
}

/// The handrail, the guardrail and the bottom rail of a railing.
fn rails(material: &str) -> String {
    [0.035, 0.05, 0.025].map(|size| format!("(AecRailing (AecImpRail @0 0 1 {size}m {size}m 4 3 {material}))")).join(" ")
}

/// A square post or baluster.
fn upright(class: &str, size: f64, material: &str, mass_style: &str) -> String {
    format!(
        r#"({class} (AecImpRailingVerticalCompMassing 0 0 4 3 0 {material}
        (AecImpMassElemBox 0 1 - 0,0,0 1,0,0 0,1,0 0,0,1 "" @0 "" 0 {mass_style} {size}m {size}m 0)))"#
    )
}

/// How far rails reach past their ends.
const EXTENSIONS: &str = "0.25m 0.25m 0.25m 0.25m 0.25m 0.25m 0.25m 0.25m 0 0 0 0 0 0 0 0 1 1";

fn node_shape(outline: &[Vector2]) -> String {
    let mut lines = String::new();
    for (from, to) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        write!(lines, " (0 {},{} {},{})", from.x, from.y, to.x - from.x, to.y - from.y).unwrap();
    }
    let (count, profile) = (outline.len(), profile(outline));
    format!(
        r#"(AecsImpMemberNodeShape "" - 0 [(AecsMemberNodeShapeDef - {count}{lines}) (AecsMemberNodeShapeDef (AecGeProfile {profile}) 0)]) -"#
    )
}

fn member_style(shape: Handle, material: Handle) -> String {
    let (shape, material) = (shape.value(), material.value());
    format!(
        r#"(AecsImpMemberStyle "" - 0 [(AecsMemberComponent (AecsMemberNodeComponent @{shape} 1 0 0,0 0 (AecsMemberNodeId 0 0))
        (AecsMemberNodeComponent @0 1 0 0,0 0 (AecsMemberNodeId 1 0)) 1 1 "Unnamed" 0 0 @{material})] 1) {BOUND}"#
    )
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The record of an entity as text.
fn entity_text(new: &NewArchObject, style: Handle, anchor: Handle, others: &Others) -> Result<String, DxfError> {
    let at = |v: Vector3| format!("{},{},{}", v.x, v.y, v.z);
    let ArchPlace { origin, x_axis, y_axis, z_axis } = new.place;
    let placed = format!(
        "0 1 - {} {} {} {} {} @{}",
        at(origin),
        at(x_axis),
        at(y_axis),
        at(z_axis),
        quoted(&new.identifier),
        anchor.value()
    );
    let style = format!("@{}", style.value());
    let material = format!("@{}", others.material.value());
    Ok(match &new.object {
        ArchObject::Wall { length, width, height } => {
            let group = others.group.value();
            format!("(AecImpWallLinear {placed} {style} @{group} {height} 0 {width} 0 - - [] [] [] [] [] 2 [] {length}) {BOUND}")
        }
        ArchObject::Opening { fill, width, height, .. } => match fill {
            OpeningFill::Nothing => format!("(AecImpOpening {placed} {width} {height} 0.3m 0 @0) {NO_BOUND}"),
            OpeningFill::Door => format!("(AecImpDoor {placed} {width} {height} 0.3m 50 0.3m 1 {style}) -"),
            OpeningFill::Window | OpeningFill::CornerWindow => {
                let corner = i32::from(*fill == OpeningFill::CornerWindow);
                let right_angle = std::f64::consts::FRAC_PI_2;
                format!("(AecImpWindow {placed} {width} {height} 0.3m 0 0.3m 1 {style} {corner} 0 {width} {width} {right_angle} 1) -")
            }
            OpeningFill::Assembly => format!("(AecImpWindowAssembly {placed} {} {width} {height} 0) -", grid_assembly(&style)),
        },
        ArchObject::CurtainWall { length, height } => {
            format!("(AecImpCurtainWallLayout {placed} {} {height} 0 @0 1 (0 0,0 {length},0) - -) -", grid_assembly(&style))
        }
        ArchObject::CurtainWallUnit { width, height } => {
            format!("(AecImpCurtainWallUnit {placed} {} {width} {height}) -", grid_assembly(&style))
        }
        ArchObject::Stair { width, height, tread, risers } => {
            if *risers < 2 {
                return Err(invalid("a stair needs two risers"));
            }
            let (riser, run) = (height / f64::from(*risers), tread * f64::from(risers - 1));
            let half = width / 2.0;
            let turns = " 0".repeat(usize::try_from(*risers).unwrap_or(0));
            let winder = others.winder.value();
            format!(
                "(AecImpStair {placed} (AecStairCalculatorData (AecImpStairCalculatorData {height} {height} {run} {riser} {tread}
                {} 0.05m 0 0 0.25m 0 0 0.25m 2.1m 1.5m 0.01m 0.05m 0.16m 0.16m {risers} 41
                (AecStairCalculatorLimits (AecImpStairCalculatorLimits 0.14m 0.18m 0.2m 0.25m 0.27m 0.37m 0.59m 0.63m 0.65m
                0.11m 0.12m 0.13m 0.46m 0.46m 0.47m 18 0.1m 0.8m)) 1 1 0.05m 0 0 0))
                (AecStairCreatorMultiLanding 2 2 0,0 0 {run},0 0 {width}) {style} 0 0 0 1 0 3713
                [(AecStairFlight (AecImpStairFlightLinear - - - - {half} {half} {half} {half} -1 -1 0,0 {run},0))]
                0 0 3 0.54m 0 0.054m 0 0.01m @{winder} {risers}{turns} 0 15 3m
                [(AecStairFlightSpan {run} 0 0 0 0 15 3 1 1m {tread} {risers} 0)] 0 [] [] - - -) -",
                2.0 * riser + tread
            )
        }
        ArchObject::Railing { path } => {
            if path.len() < 2 {
                return Err(invalid("a railing needs two points"));
            }
            let mass = format!("@{}", others.mass.value());
            let line = curve(path, false, |_| SEGMENT.into());
            let rails = rails(&material);
            let (handrail, rest) = rails.split_once(" (AecRailing ").ok_or_else(|| invalid("no handrail"))?;
            let (baluster, post) =
                (upright("AecBaluster", 0.02, &material, &mass), upright("AecRailingPost", 0.1, &material, &mass));
            format!(
                "(AecImpRailing {placed} 0.9m 1.07m 0.1m 0 0.07m (AecRailingLowerProfile (AecGePolyline2d {line}) 0 0 0 0 0)
                {handrail} (AecRailing {rest} 0.12m {baluster} 0 1.5m {post} {post} 3 954 [] {style} 1.07m 0.9m 0.1m 0.12m 1 2
                0.07m 2 - {EXTENSIONS} 0.07m 2 {post} {post}) -"
            )
        }
        ArchObject::Slab { outline, thickness } | ArchObject::RoofSlab { outline, thickness } => {
            if outline.len() < 3 {
                return Err(invalid("a slab needs three corners"));
            }
            let right_angle = std::f64::consts::FRAC_PI_2;
            let ring = curve(outline, true, |index| format!("(AecGeSlabEdge 8 0 - {index} @0 {right_angle} 0 0)"));
            format!(
                "(AecImpSlab {placed} (AecGeSlabFace (AecGeProfile [(AecGeSlabLoop {ring} 0 0)] 1 -) 0 0 0)
                {style} 0 0 {thickness} 0,0,0 0 [] []) -"
            )
        }
        ArchObject::Roof { outline, thickness, slope, plate, overhang } => {
            if outline.len() < 3 {
                return Err(invalid("a roof needs three corners"));
            }
            let segment = format!("(AecGeRoofSegment 8 0 - 1 {overhang} 1 1 1 {plate} 1 1 1 {slope} 0)");
            let ring = curve(outline, true, |_| segment.clone());
            format!("(AecImpRoof {placed} (AecGeRoofBody {thickness} 0 (AecGeRoofProfile [(AecGeRing {ring})] 1 -) -) {material}) -")
        }
        ArchObject::Space { outline, height, name } => {
            if outline.len() < 3 {
                return Err(invalid("a space needs three corners"));
            }
            let (ring, name) = (profile(outline), quoted(name));
            format!("(AecImpSpaceExtrusion {placed} {style} ({ring}) {height} 0 0 0 0 - - - 0 0 0 0 0 0 {name} @0 [] 0 - -) -")
        }
        ArchObject::Zone { name, spaces } => {
            let mut members = String::new();
            for space in spaces {
                write!(members, "(AecZoneInterferenceData 0 @{}/4 0 0)", space.value()).unwrap();
            }
            format!("(AecImpZone {placed} {style} {} @0 0 0 [{members}] [] 1 1 0 0) -", quoted(name))
        }
        ArchObject::ColumnGrid { x, y } | ArchObject::CeilingGrid { x, y } => {
            format!("(AecImpLayoutGrid2d {placed} (AecGeGridUVRect {}) @0/4 0) -", grid(x, y)?)
        }
        ArchObject::Member { length, role } => {
            let role = match role {
                MemberUse::Beam => 1,
                MemberUse::Brace => 2,
                MemberUse::Column => 3,
            };
            let path = curve(&[Vector2::new(0.0, 0.0), Vector2::new(*length, 0.0)], false, |_| SEGMENT.into());
            format!("(AecsImpMember {placed} {style} ({path}) 0 {role} 0 0 0 0 [] 0 [] [] 0) -")
        }
        ArchObject::Mass(form) => {
            let (class, sizes) = match *form {
                MassForm::Box { width, depth, height } => ("Box", format!("{width} {depth} {height}")),
                MassForm::Pyramid { width, depth, height } => ("Pyramid", format!("{width} {depth} {height}")),
                MassForm::RightTriangle { width, depth, height } => ("RightTriangle", format!("{width} {depth} {height}")),
                MassForm::IsoscelesTriangle { width, depth, height } => ("Isoc", format!("{width} {depth} {height}")),
                MassForm::Gable { width, depth, height, rise } => ("Gable", format!("{width} {depth} {height} {rise}")),
                MassForm::Arch { width, depth, radius, height } => ("Arch", format!("{width} {depth} {radius} {height}")),
                MassForm::BarrelVault { radius, width } => ("BarrelVault", format!("{radius} {width}")),
                MassForm::Cylinder { radius, height } => ("Cylinder", format!("{radius} {height}")),
                MassForm::Cone { radius, height } => ("Cone", format!("{radius} 0 {height}")),
                MassForm::Dome { radius } => ("Dome", format!("{radius}")),
                MassForm::Sphere { radius } => ("Sphere", format!("{radius}")),
            };
            format!("(AecImpMassElem{class} {placed} \"\" 0 {style} {sizes}) -")
        }
    })
}

/// The values of a framed grid whose cells all follow its style.
fn grid_assembly(style: &str) -> String {
    format!("0 {style} 0 0 0 [] [] [] [] [] [] [] - []")
}

/// The values of a rectangular grid with lines at `x` and `y`: one distance
/// for even bays, the lines themselves otherwise.
fn grid(x: &[f64], y: &[f64]) -> Result<String, DxfError> {
    let axis = |lines: &[f64]| {
        let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
            return Err(invalid("a grid needs lines both ways"));
        };
        let size = last - first;
        if lines.len() < 2 || *first != 0.0 || !lines.is_sorted_by(|a, b| a < b) {
            return Err(invalid("the lines of a grid must go up from zero"));
        }
        let bay = size / (lines.len() - 1) as f64;
        let even = lines.windows(2).all(|pair| (pair[1] - pair[0] - bay).abs() <= 1e-9 * size);
        Ok((size, bay, even))
    };
    let ((x_size, x_bay, x_even), (y_size, y_bay, y_even)) = (axis(x)?, axis(y)?);
    let mut next = 0;
    let mut nodes = |lines: &[f64], even: bool| {
        let mut text = String::new();
        for line in lines.iter().filter(|_| !even) {
            next += 1;
            write!(text, "(AecLayoutCurveNode {next} {line})").unwrap();
        }
        text
    };
    let (x_nodes, y_nodes) = (nodes(x, x_even), nodes(y, y_even));
    let (x_kind, y_kind) = (i32::from(!x_even), i32::from(!y_even));
    Ok(format!("{x_size} {y_size} {x_bay} {y_bay} 0 0 0 0 {x_kind} {y_kind} {next} [{x_nodes}] [{y_nodes}]"))
}

fn invalid(message: &str) -> DxfError {
    DxfError::Parse(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DwgReader, DwgWriter, EntityType};

    #[test]
    fn every_kind_reads_back_as_written() {
        let place =
            ArchPlace { origin: Vector3::ZERO, x_axis: Vector3::UNIT_X, y_axis: Vector3::UNIT_Y, z_axis: Vector3::UNIT_Z };
        let new = |object| NewArchObject { object, place, style: None, identifier: "{1}".into() };
        let ring = vec![Vector2::new(0.0, 0.0), Vector2::new(4.0, 0.0), Vector2::new(4.0, 3.0), Vector2::new(0.0, 3.0)];
        let mut document = CadDocument::new();
        document.version = crate::types::DxfVersion::AC1032;
        let wall = ArchObject::Wall { length: 6.0, width: 0.2, height: 3.0 };
        let wall = add_arch_objects(&mut document, 1.0, None, &[new(wall)]).unwrap()[0];
        let seat = Some(WallSeat { wall, along: 1.0, sill: 0.0, reversed: false, flipped: true });
        use OpeningFill::*;
        let openings = [Nothing, Door, Window, CornerWindow, Assembly];
        let mut objects: Vec<_> =
            openings.map(|fill| ArchObject::Opening { fill, width: 1.0, height: 2.0, seat }).into();
        objects.extend([
            ArchObject::CurtainWall { length: 5.0, height: 3.0 },
            ArchObject::CurtainWallUnit { width: 1.0, height: 3.0 },
            ArchObject::Stair { width: 1.0, height: 3.0, tread: 0.28, risers: 17 },
            ArchObject::Railing { path: ring.clone() },
            ArchObject::Slab { outline: ring.clone(), thickness: 0.2 },
            ArchObject::RoofSlab { outline: ring.clone(), thickness: 0.2 },
            ArchObject::Roof { outline: ring.clone(), thickness: 0.2, slope: 0.5, plate: 3.0, overhang: 0.3 },
            ArchObject::Space { outline: ring, height: 3.0, name: r#"A "1" \ b"#.into() },
            ArchObject::Zone { name: "Z".into(), spaces: vec![wall] },
            ArchObject::ColumnGrid { x: vec![0.0, 6.0, 12.0], y: vec![0.0, 4.0, 9.0] },
            ArchObject::CeilingGrid { x: vec![0.0, 6.0], y: vec![0.0, 4.0] },
            ArchObject::Member { length: 3.0, role: MemberUse::Column },
            ArchObject::Mass(MassForm::Box { width: 1.0, depth: 1.0, height: 1.0 }),
            ArchObject::Mass(MassForm::Gable { width: 1.0, depth: 1.0, height: 1.0, rise: 0.4 }),
            ArchObject::Mass(MassForm::Arch { width: 1.0, depth: 1.0, radius: 0.4, height: 1.0 }),
            ArchObject::Mass(MassForm::BarrelVault { radius: 1.0, width: 1.0 }),
            ArchObject::Mass(MassForm::Cone { radius: 1.0, height: 1.0 }),
            ArchObject::Mass(MassForm::Sphere { radius: 1.0 }),
        ]);
        let new: Vec<_> = objects.into_iter().map(new).collect();
        let handles = add_arch_objects(&mut document, 1.0, None, &new).unwrap();
        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        let record = |document: &CadDocument, handle| {
            let Some(EntityType::Extended(entity)) = document.get_entity(handle) else { panic!("{handle:?} is gone") };
            entity.data.toolset_record().unwrap().1.native_record().unwrap()
        };
        for handle in handles {
            assert_eq!(record(&back, handle), record(&document, handle));
        }
        for object in back.objects.values().filter_map(|object| object.toolset_record()) {
            object.1.native_record().unwrap();
        }
    }
}
