//! New building services in an open drawing, as complete native records.
//!
//! [`add_mep_objects`] writes runs of duct, pipe, conduit and cable tray,
//! plumbing lines, wires, devices, panels, equipment and labels, each with the
//! style, system and layer it needs. What the drawing already has is used; what
//! it lacks is added.

use crate::classes::aec::arch::{ensure_layer_as, ArchPlace};
use crate::classes::aec::property_set::{ensure_named_dictionary, entry, list, named_dictionary};
use crate::classes::aec::record::{add_native_entities, add_native_objects, from_text, quoted, NewObject};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::{Handle, Vector3};
use crate::CadDocument;
use std::fmt::Write as _;

/// What a run carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Duct,
    Pipe,
    Conduit,
    CableTray,
}

/// The outline a run has across its path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RunSection {
    Round { diameter: f64 },
    Rectangular { width: f64, height: f64 },
}

/// A new object in the axes of its [`ArchPlace`]. Lengths are in drawing units.
#[derive(Debug, Clone, PartialEq)]
pub enum MepObject {
    /// A straight run along X. Where it meets another, its ends are cut along
    /// planes with the normals `start_cut` and `end_cut`; zero cuts it square.
    Run { kind: RunKind, section: RunSection, length: f64, start_cut: Vector3, end_cut: Vector3 },
    /// A flexible duct or pipe along `path`.
    Flex { kind: RunKind, diameter: f64, path: Vec<Vector3> },
    /// A plumbing line along X.
    PlumbingLine { length: f64 },
    /// An arc of `sweep` radians from the X axis around the Z axis.
    Wire { radius: f64, sweep: f64 },
    /// What the block `block` shows, in plan and as a model.
    Device { block: Handle, elevation: f64 },
    Panel { block: Handle, elevation: f64, name: String },
    Equipment { block: Handle },
    /// The size of the run `run`, or `text`, `distance` from the start of it.
    Label { run: Handle, distance: f64, text: String },
}

/// An object to add, with the ones its ends join: indices into the objects
/// added with it.
#[derive(Debug, Clone, PartialEq)]
pub struct NewMepObject {
    pub object: MepObject,
    pub place: ArchPlace,
    pub before: Option<usize>,
    pub after: Option<usize>,
    /// A braced GUID, new for every object.
    pub identifier: String,
}

/// The names one kind of object goes by.
struct Kind {
    dxf_name: &'static str,
    class: &'static str,
    layer: &'static str,
    /// What its connectors carry: air, fluid, power, trays or conduits.
    domain: i32,
    connector: &'static str,
    /// Dictionary and class of its systems, and the one a new drawing gets.
    system: (&'static str, &'static str, &'static str, &'static str),
}

const AIR: (&str, &str, &str, &str) = ("AECB_DUCTSYSTEMDEFS", "AECB_DUCTSYSTEMDEF", "AecbDbDuctSystemDef", "0 -1 -1 -1");
const FLUID: (&str, &str, &str, &str) = ("AECB_PIPESYSTEMDEFS", "AECB_PIPESYSTEMDEF", "AecbDbPipeSystemDef", "0 -1");
const POWER: (&str, &str, &str, &str) = ("AECB_ELECSYSTEMDEFS", "AECB_ELECSYSTEMDEF", "AecbDbElecSystemDef", "0 1");
const PLUMBING: (&str, &str, &str, &str) =
    ("AECB_PLUMBINGSYSTEMDEFS", "AECB_PLUMBINGSYSTEMDEF", "AecbDbPlumbingSystemDef", "0 1 @0 @0");

impl MepObject {
    fn kind(&self) -> Result<Kind, DxfError> {
        let kind = |dxf_name, class, layer, domain, connector, system| Kind { dxf_name, class, layer, domain, connector, system };
        Ok(match self {
            Self::Run { kind: run, .. } => match run {
                RunKind::Duct => kind("AECB_DUCT", "Duct", "M-Duct", 1, "HVAC Connector Style", AIR),
                RunKind::Pipe => kind("AECB_PIPE", "Pipe", "M-Pipe", 2, "Pipe Connector Style", FLUID),
                RunKind::Conduit => kind("AECB_CONDUIT", "Conduit", "E-Cndt", 6, "Conduit Connector Style", POWER),
                RunKind::CableTray => kind("AECB_CABLETRAY", "CableTray", "E-Tray", 5, "Cable Tray Connector Style", POWER),
            },
            Self::Flex { kind: RunKind::Duct, .. } => {
                kind("AECB_DUCTFLEX", "DuctFlex", "M-Duct-Flex", 1, "HVAC Connector Style", AIR)
            }
            Self::Flex { kind: RunKind::Pipe, .. } => {
                kind("AECB_PIPEFLEX", "PipeFlex", "M-Pipe-Flex", 2, "Pipe Connector Style", FLUID)
            }
            Self::Flex { .. } => return Err(invalid("only ducts and pipes are flexible")),
            Self::PlumbingLine { .. } => {
                kind("AECB_SCHEMATIC_PIPE", "SchematicPipe", "P-Pipe", 2, "Pipe Connector Style", PLUMBING)
            }
            Self::Wire { .. } => kind("AECB_WIRE", "Wire", "E-Wire", 3, "Electric Connector Style", POWER),
            Self::Device { .. } => kind("AECB_DEVICE", "Device", "E-Devc", 0, "", POWER),
            Self::Panel { .. } => kind("AECB_PANEL", "Panel", "E-Panl", 0, "", POWER),
            Self::Equipment { .. } => kind("AECB_MVPART", "MvPart", "M-Eqpm", 0, "", FLUID),
            Self::Label { .. } => kind("AECB_LABEL_CURVE", "LabelCurve", "M-Anno-Labl", 0, "", AIR),
        })
    }
}

/// Adds `new` to model space or to `owner` and returns their handles: all of
/// them, or none when one cannot be written.
///
/// `metre` is the number of drawing units to the metre. For drawings from
/// AC1024 on.
pub fn add_mep_objects(
    document: &mut CadDocument,
    metre: f64,
    owner: Option<Handle>,
    new: &[NewMepObject],
) -> Result<Vec<Handle>, DxfError> {
    if !metre.is_finite() || metre <= 0.0 {
        return Err(invalid("the drawing unit must have a length"));
    }
    let handles: Vec<Handle> = new.iter().map(|_| document.allocate_handle()).collect();
    let mut entities = Vec::with_capacity(new.len());
    for (new, handle) in new.iter().zip(&handles) {
        let kind = new.object.kind()?;
        let (layer, layer_handle) = ensure_layer_as(document, kind.layer, None)?;
        let mut common = EntityCommon::new();
        common.handle = *handle;
        common.owner_handle = owner.unwrap_or(document.header.model_space_block_handle);
        common.layer = layer;
        common.layer_handle = Some(layer_handle);
        let joined = |index: Option<usize>| index.and_then(|index| handles.get(index)).copied();
        let text = entity_text(document, metre, &kind, new, [joined(new.before), joined(new.after)])?;
        entities.push((kind.dxf_name, common, from_text(&format!("AecbDb{}", kind.class), &text, metre)?));
    }
    add_native_entities(document, entities)
}

fn at(v: Vector3) -> String {
    format!("{},{},{}", v.x, v.y, v.z)
}

fn entity_text(
    document: &mut CadDocument,
    metre: f64,
    kind: &Kind,
    new: &NewMepObject,
    joined: [Option<Handle>; 2],
) -> Result<String, DxfError> {
    let ArchPlace { origin, x_axis, y_axis, z_axis } = new.place;
    let class = kind.class;
    let placed = format!(
        "0 1 - {} {} {} {} {} @0",
        at(origin),
        at(x_axis),
        at(y_axis),
        at(z_axis),
        quoted(&new.identifier)
    );
    let style = style(document, metre, &new.object)?;
    if let MepObject::Label { run, distance, .. } = &new.object {
        let (run, style) = (run.value(), style.value());
        return Ok(format!("(AecbImpLabelCurve {placed} 0 2 2 [(AecbLabelCurveAnchor 1 {distance})] @{run} @{style}) -"));
    }
    let system = system(document, metre, kind.system)?.value();
    let connectors = connectors(document, metre, kind, &new.object, joined, system)?;
    // No stored picture, no crossings.
    let shared = |list: &str, rest: &str| {
        format!(
            "{placed} [{connectors}] @{} (AecbPropertyList []) 0 1 0 1 0 0 0 (AecbContextData) 0 {list} {} @{}/5 @{}/5 {} {} {rest}",
            style.value(),
            i32::from(joined.iter().any(Option::is_some)),
            joined[0].unwrap_or(Handle::NULL).value(),
            joined[1].unwrap_or(Handle::NULL).value(),
            if joined[0].is_some() { 2 } else { 0 },
            if joined[1].is_some() { 1 } else { 0 },
        )
    };
    let text = match &new.object {
        MepObject::Run { section, length, start_cut, end_cut, .. } => {
            let guide = format!("(AecbGeGuideLineSeg3d 0,0,0 1,0,0 0,0,1 {length})");
            let segment = segment(&profile(*section), &guide, *start_cut, *end_cut, 384, 1);
            shared(&segment, "0 0 1 1 0 0 @0 @0 @0 @0")
        }
        MepObject::Flex { diameter, path, .. } => {
            let profile = profile(RunSection::Round { diameter: *diameter });
            let ways: Vec<(Vector3, Vector3, f64)> = path
                .windows(2)
                .map(|ends| (ends[0], ends[1] - ends[0], (ends[1] - ends[0]).length()))
                .filter(|(_, _, length)| *length > 0.0)
                .collect();
            if ways.is_empty() {
                return Err(invalid("a flexible run needs two points"));
            }
            let mut list = String::from("[");
            for (k, (start, way, length)) in ways.iter().enumerate() {
                let way = *way / *length;
                // The profile keeps its upper side up.
                let side = if way.x.abs() + way.y.abs() > 1e-9 { Vector3::UNIT_Z } else { Vector3::UNIT_Y };
                let up = (side - way * side.dot(&way)).normalize();
                let guide = format!("(AecbGeGuideLineSeg3d {} {} {} {length})", at(*start), at(way), at(up));
                // Two pieces meet halfway between their directions.
                let mitre = |other: Option<&(Vector3, Vector3, f64)>, sign: f64| match other {
                    Some((_, other, length)) => (way + *other / *length).normalize() * sign,
                    None => Vector3::ZERO,
                };
                let before = k.checked_sub(1).and_then(|k| ways.get(k));
                list += &segment(&profile, &guide, mitre(before, -1.0), mitre(ways.get(k + 1), 1.0), 384, 1);
            }
            list.push(']');
            shared(&list, "0 0 1 1 4 0 6 0 6")
        }
        MepObject::PlumbingLine { length } => {
            let piece = format!("(AecbImpSchematicSegment {ORIGIN} 1 0,0,0 1,0,0 {length},0,0 0,0,0 1,0,0 3)");
            shared(&format!("[{piece}]"), "1")
        }
        MepObject::Wire { radius, sweep } => {
            let guide = format!("(AecbGeGuideCircleArc3d 0,0,0 1,0,0 0,0,1 {radius} {sweep})");
            let segment = segment("-", &guide, Vector3::ZERO, Vector3::ZERO, 432, 2);
            let mark = r#"[(AecbWireMark 0.5)] "<None>" "<None>" "<None>" "<None>""#;
            shared(&format!("[{segment}]"), &format!("0 0 0 8 {mark}"))
        }
        MepObject::Device { elevation, .. } => {
            shared("[]", &format!("0 0 0 0 0 0 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 {elevation} @{system}"))
        }
        MepObject::Panel { elevation, name, .. } => shared(
            "[]",
            &format!("0 0 0 0 0 0 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 {elevation} 0 0 1 0 0 0 0 0 {} \"\" @{system}", quoted(name)),
        ),
        MepObject::Equipment { .. } => shared("[]", "0 0 0 0 0 0 0 0 0 1"),
        MepObject::Label { .. } => String::new(),
    };
    Ok(format!("(AecbImp{class} {text}) -"))
}

/// The start of an object that lies within another one, in its axes.
const ORIGIN: &str = r#"0 1 - 0,0,0 1,0,0 0,1,0 0,0,1 "" @0"#;

/// One piece of a run: `profile` along `guide`. `shape` is 1 for what has a
/// section and 2 for a line.
fn segment(profile: &str, guide: &str, start_cut: Vector3, end_cut: Vector3, flags: i32, shape: i32) -> String {
    let angle = if shape == 1 { -100 } else { 0 };
    format!(
        "(AecbImpSegment {ORIGIN} \"\" 0 @0 {profile} - 0 {angle} 0 0 {shape} 0,0 0,0 5 5 [{guide}] {} {} 0 0 {flags})",
        at(start_cut),
        at(end_cut)
    )
}

/// The outline of a run from the corner of the box around it.
fn profile(section: RunSection) -> String {
    const SIDE: &str = "(AecGeSegment2d 8 0 -)";
    let (count, sides, corners) = match section {
        RunSection::Round { diameter } => {
            let radius = diameter / 2.0;
            (1, SIDE.to_string(), format!("0 {radius} {radius} {radius}"))
        }
        RunSection::Rectangular { width, height } => {
            (4, [SIDE; 4].join(" "), format!("1 0 0 1 {width} 0 1 {width} {height} 1 0 {height}"))
        }
    };
    format!(r#"(AecGeProfile [(AecGeRing 70 "" 70 {count} {sides} 1 1 {corners} -)] 1 -)"#)
}

/// The ends of an object, and the one that stands for its whole length.
fn connectors(
    document: &mut CadDocument,
    metre: f64,
    kind: &Kind,
    object: &MepObject,
    joined: [Option<Handle>; 2],
    system: u64,
) -> Result<String, DxfError> {
    if kind.domain == 0 {
        return Ok(String::new());
    }
    let style = connector_style(document, metre, kind.connector)?.value();
    let domain = kind.domain;
    let (ends, wire) = match object {
        MepObject::PlumbingLine { .. } => (4, 0),
        MepObject::Wire { .. } => (2, 1),
        _ => (2, 0),
    };
    let color = if wire == 1 { " 100" } else { "" };
    let mut text = String::new();
    for id in 1..=ends {
        let (x, other) = match (ends, id) {
            (4, 1 | 2) => (id, None),
            (4, _) => (0, None),
            _ => (0, joined[id as usize - 1].map(|other| (other.value(), 3 - id))),
        };
        write!(text, "(AecbConnector 1 {} 1,0,0 {id} {id} {domain} {x} 0 0 0 {} {wire}{color} \"\" @{style} @{system}", ends + 1, 1 - wire)
            .unwrap();
        match other {
            Some((other, end)) => write!(text, " 1 @{other} 1 {end})").unwrap(),
            None => text.push_str(" 0 0)"),
        }
    }
    let linked: String = (1..=ends).map(|id| format!("{id} ")).collect();
    let id = ends + 1;
    write!(text, "(AecbConnector {ends} {linked}1,0,0 {id} -1 {domain} 0 0 0 1 {} {wire}{color} \"\" @{style} @{system} 0 0)", 1 - wire)
        .unwrap();
    Ok(text)
}

fn add_style(
    document: &mut CadDocument,
    metre: f64,
    (dictionary, dxf_name, class): (&str, &'static str, &str),
    name: &str,
    text: &str,
) -> Result<Handle, DxfError> {
    if let Some(known) = named_dictionary(document, dictionary).and_then(|listed| entry(listed, name)) {
        return Ok(known);
    }
    let record = from_text(class, text, metre)?;
    let owner = ensure_named_dictionary(document, dictionary)?;
    let added = add_native_objects(document, &[NewObject { dxf_name, owner, record }])?;
    let handle = added.first().copied().ok_or_else(|| invalid("the style was not added"))?;
    list(document, owner, name, handle);
    Ok(handle)
}

fn connector_style(document: &mut CadDocument, metre: f64, name: &str) -> Result<Handle, DxfError> {
    // What has to agree between two connectors before they join.
    let rules = ["ConnectionType", "Domain", "System", "ExtendedGeometry"].map(|rule| format!("(AecbRl{rule} 2)")).join(" ");
    let text = format!(r#"(AecbImpConnectorStyle "" - 0 [[{rules}]] 1 "Standard") -"#);
    add_style(document, metre, ("AECB_CONNECTOR_STYLES", "AECB_CONNECTOR_STYLE", "AecbDbConnectorStyle"), name, &text)
}

/// The system an object belongs to: `Standard`, or the first one listed.
fn system(
    document: &mut CadDocument,
    metre: f64,
    (dictionary, dxf_name, class, own): (&'static str, &'static str, &'static str, &str),
) -> Result<Handle, DxfError> {
    let listed = named_dictionary(document, dictionary);
    if let Some(known) = listed.and_then(|listed| entry(listed, "Standard").or_else(|| Some(listed.entries.first()?.1))) {
        return Ok(known);
    }
    let (_, own) = own.split_once(' ').unwrap_or(("", own));
    let class_name = class.replacen("AecbDb", "AecbImp", 1);
    let text = format!(r#"({class_name} "" - 0 0 0 [] "" "" "" [] 0 (AecbPropertyList []) 0 0.3m 0.05m 0.25 @0 {own}) -"#);
    add_style(document, metre, (dictionary, dxf_name, class), "Standard", &text)
}

/// A property of a part: its short name, what it is, its number and its value
/// with the type before it (1 a size, 3 yes or no, 4 a text).
fn property(name: &str, caption: &str, row: i32, number: i32, value: &str) -> String {
    format!(r#"(AecbProperty "{name}" "{caption}" "" 1 0 {row} {number} 0 2 {value} 1)"#)
}

/// What a part of a catalogue says of itself.
fn part(domain: &str, kind: &str, name: &str, section: RunSection) -> String {
    let mut list = String::from("(AecbPropertyList [");
    for row in 1..=2 {
        match section {
            RunSection::Round { diameter } => list += &property(&format!("D{row}"), "Diameter", row, 600, &format!("1 1 {diameter}")),
            RunSection::Rectangular { width, height } => {
                list += &property(&format!("RW{row}"), "Width", row, 604, &format!("1 1 {width}"));
                list += &property(&format!("RH{row}"), "Height", row, 603, &format!("1 1 {height}"));
            }
        }
        let shape = if matches!(section, RunSection::Round { .. }) { "Round" } else { "Rectangular" };
        list += &property(&format!("DCD{row}"), "Connection Domain", row, 500, &format!("4 1 \"{domain}\""));
        list += &property(&format!("DCS{row}"), "Connection Shape", row, 502, &format!("4 1 \"{shape}\""));
    }
    list += &property("Domain", "Part Domain", 0, 800, &format!("4 1 \"{domain}\""));
    list += &property("Type", "Part Type", 0, 801, &format!("4 1 \"{kind}\""));
    list += &property("PartName", "Part Name", 0, 803, &format!("4 1 {}", quoted(name)));
    list.push_str("])");
    list
}

/// The style `object` takes, added when the drawing has none like it.
fn style(document: &mut CadDocument, metre: f64, object: &MepObject) -> Result<Handle, DxfError> {
    match object {
        MepObject::Run { kind, section, .. } => {
            let (dictionary, dxf_name, class, domain, word) = match kind {
                RunKind::Duct => ("AECB_DUCT_STYLES", "AECB_DUCT_STYLE", "DuctStyle", "Duct_Component", "Duct"),
                RunKind::Pipe => ("AECB_PIPE_STYLES", "AECB_PIPE_STYLE", "PipeStyle", "Pipe_Component", "Pipe"),
                RunKind::Conduit => ("AECB_CONDUIT_STYLES", "AECB_CONDUIT_STYLE", "ConduitStyle", "Conduit_Component", "Conduit"),
                RunKind::CableTray => {
                    ("AECB_CABLETRAY_STYLES", "AECB_CABLETRAY_STYLE", "CableTrayStyle", "CableTray_Component", "Cable Tray")
                }
            };
            let (name, size, shape) = match *section {
                RunSection::Round { diameter } => (format!("{word} {}", short(diameter)), [diameter; 2], 1),
                RunSection::Rectangular { width, height } => {
                    (format!("{word} {} x {}", short(width), short(height)), [width, height], 2)
                }
            };
            // The profile is listed by its shape and sizes, as the parts of a
            // catalogue have it.
            let letter = if shape == 1 { "CRound" } else { "CRect" };
            let listed = format!("{letter}_{:.3}_{:.3}", size[0], size[1]);
            let text = format!(r#"(AecbImpProfileDef "" - 0 {} 0,0 2 {} {} {shape}) -"#, profile(*section), size[0], size[1]);
            let outline =
                add_style(document, metre, ("AECB_PROFILE_DEFS", "AECB_PROFILE_DEF", "AecbDbProfileDef"), &listed, &text)?;
            let part = part(domain, &word.replace(' ', ""), &name, *section);
            let text = format!("(AecbImp{class} {} - 0 0 {part} @{} 0 0) -", quoted(&name), outline.value());
            add_style(document, metre, (dictionary, dxf_name, &format!("AecbDb{class}")), &name, &text)
        }
        MepObject::Flex { kind, diameter, .. } => {
            let (dictionary, dxf_name, class, domain, word) = match kind {
                RunKind::Duct => ("AECB_DUCTFLEX_STYLES", "AECB_DUCTFLEX_STYLE", "DuctFlexStyle", "Duct_Component", "Flex Duct"),
                _ => ("AECB_PIPEFLEX_STYLES", "AECB_PIPEFLEX_STYLE", "PipeFlexStyle", "Pipe_Component", "Flex Pipe"),
            };
            let name = format!("{word} {}", short(*diameter));
            let part = part(domain, &word.replace(' ', "_"), &name, RunSection::Round { diameter: *diameter });
            let text = format!("(AecbImp{class} {} - 0 0 [] {part}) -", quoted(&name));
            add_style(document, metre, (dictionary, dxf_name, &format!("AecbDb{class}")), &name, &text)
        }
        MepObject::PlumbingLine { .. } => {
            let names = ("AECB_SCHEMATIC_PIPE_STYLES", "AECB_SCHEMATICPIPE_STYLE", "AecbDbSchematicPipeStyle");
            add_style(document, metre, names, "Standard", r#"(AecbImpSchematicPipeStyle "" - 0 0 2 0.0025 0 0 0) -"#)
        }
        MepObject::Wire { .. } => {
            let tick = "@0 0.0025 0.7853981633974483";
            let text = format!(
                r#"(AecbImpWireStyle "" - 0 0 [] (AecbPropertyList []) 0 0 0 0 0.0025 1 @0 @0 0.0025 0.0025 {tick} {tick} {tick} 2
                0 0 0 "" "" "" "" "" "" "" "" "" "" "" 60 60 100 0 {tick} 0.0025) -"#
            );
            add_style(document, metre, ("AECB_WIRE_STYLES", "AECB_WIRE_STYLE", "AecbDbWireStyle"), "Standard", &text)
        }
        MepObject::Device { block, .. } => {
            let names = ("AECB_DEVICE_STYLES", "AECB_DEVICE_STYLE", "AecbDbDeviceStyle");
            part_style(document, metre, names, *block, &[("DevicePlan", 1), ("DeviceModel", 127)])
        }
        MepObject::Panel { block, .. } => {
            let names = ("AECB_PANEL_STYLES", "AECB_PANEL_STYLE", "AecbDbPanelStyle");
            part_style(document, metre, names, *block, &[("PanelPlan", 1), ("PanelModel", 127)])
        }
        MepObject::Equipment { block } => {
            let names = ("AECB_MVPART_STYLES", "AECB_MVPART_STYLE", "AecbDbMvPartStyle");
            part_style(document, metre, names, *block, &[("MvPart1Line", 127), ("MvPart2Line", 127), ("MvPartModel", 127)])
        }
        MepObject::Label { text, .. } => {
            // The size of the run, or a text of its own.
            let (name, flags) = if text.is_empty() { ("Standard".to_string(), 1) } else { (text.clone(), 0) };
            let text_style = document.text_styles.get("Standard").map_or(Handle::NULL, |style| style.handle).value();
            let text = format!(
                r#"(AecbImpLabelCurveStyle "" - 0 0 {flags} @0 {} "" "x" "" "%%c" 1,1,1 0.0025 @{text_style} 0) -"#,
                quoted(text)
            );
            add_style(document, metre, ("AECB_LABELCURVE_STYLES", "AECB_LABELCURVE_STYLE", "AecbDbLabelCurveStyle"), &name, &text)
        }
    }
}

/// A style that shows `block` in each of `views`: the kind of representation
/// and the directions it is seen from.
fn part_style(
    document: &mut CadDocument,
    metre: f64,
    names: (&str, &'static str, &str),
    block: Handle,
    views: &[(&str, i32)],
) -> Result<Handle, DxfError> {
    let name = document
        .block_records
        .iter()
        .find(|record| record.handle == block)
        .map(|record| record.name.clone())
        .ok_or_else(|| invalid("no such block"))?;
    let mut list = String::new();
    for (representation, directions) in views {
        let shown = representation_of(document, metre, representation)?.value();
        let view = representation.trim_start_matches("Device").trim_start_matches("Panel").trim_start_matches("MvPart");
        write!(list, "(AecbStyleView \"{view}\" @{} @{shown} @0 \"\" {directions} 1 0 1,1,1 1)", block.value()).unwrap();
    }
    let class = names.2.replacen("AecbDb", "AecbImp", 1);
    let text = format!(r#"({class} "" - 0 0 [{list}] [] 0 (AecbPropertyList []) 0) -"#);
    add_style(document, metre, names, &name, &text)
}

/// A kind of representation, which the drawing lists once.
fn representation_of(document: &mut CadDocument, metre: f64, name: &str) -> Result<Handle, DxfError> {
    let dxf_name = match name {
        "DevicePlan" => "AECB_DISP_REP_DEVICE_PLAN",
        "DeviceModel" => "AECB_DISP_REP_DEVICE_MODEL",
        "PanelPlan" => "AECB_DISP_REP_PANEL_PLAN",
        "PanelModel" => "AECB_DISP_REP_PANEL_MODEL",
        "MvPart1Line" => "AECB_DISP_REP_MVPART_1LINE",
        "MvPart2Line" => "AECB_DISP_REP_MVPART_2LINE",
        "MvPartModel" => "AECB_DISP_REP_MVPART_MODEL",
        _ => return Err(invalid("no such representation")),
    };
    let class = format!("AecbDbDispRep{name}");
    add_style(document, metre, ("AEC_DISP_REPS", dxf_name, &class), &class, "-")
}

fn short(size: f64) -> String {
    let text = format!("{size:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn invalid(message: &str) -> DxfError {
    DxfError::Parse(message.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::BlockRecord;

    /// Every kind of object is written, and reads back from the saved drawing.
    #[test]
    fn new_objects_survive_a_save() {
        let mut document = CadDocument::new();
        let mut block = BlockRecord::new("Part");
        block.handle = document.allocate_handle();
        block.block_entity_handle = document.allocate_handle();
        block.block_end_handle = document.allocate_handle();
        let block_handle = block.handle;
        document.block_records.add(block).unwrap();
        let place = ArchPlace { origin: Vector3::ZERO, x_axis: Vector3::UNIT_X, y_axis: Vector3::UNIT_Y, z_axis: Vector3::UNIT_Z };
        let run = |kind, section| {
            let (start_cut, end_cut) = (Vector3::ZERO, Vector3::new(1.0, 1.0, 0.0).normalize());
            MepObject::Run { kind, section, length: 3.0, start_cut, end_cut }
        };
        let (round, flat) = (RunSection::Round { diameter: 0.1 }, RunSection::Rectangular { width: 0.4, height: 0.2 });
        let path = vec![Vector3::ZERO, Vector3::UNIT_X, Vector3::new(2.0, 1.0, 0.0)];
        let objects = [
            run(RunKind::Duct, flat),
            run(RunKind::Duct, round),
            run(RunKind::Pipe, round),
            run(RunKind::Conduit, round),
            run(RunKind::CableTray, flat),
            MepObject::Flex { kind: RunKind::Duct, diameter: 0.2, path: path.clone() },
            MepObject::Flex { kind: RunKind::Pipe, diameter: 0.05, path },
            MepObject::PlumbingLine { length: 2.0 },
            MepObject::Wire { radius: 1.0, sweep: 1.5 },
            MepObject::Device { block: block_handle, elevation: 1.2 },
            MepObject::Panel { block: block_handle, elevation: 1.2, name: "P1".into() },
            MepObject::Equipment { block: block_handle },
        ];
        let mut new: Vec<NewMepObject> = objects
            .into_iter()
            .map(|object| NewMepObject { object, place, before: None, after: None, identifier: String::new() })
            .collect();
        new[0].after = Some(1);
        new[1].before = Some(0);
        let mut handles = add_mep_objects(&mut document, 1.0, None, &new).unwrap();
        for text in ["", "AHU"] {
            let object = MepObject::Label { run: handles[0], distance: 1.5, text: text.into() };
            let label = NewMepObject { object, place, before: None, after: None, identifier: String::new() };
            handles.extend(add_mep_objects(&mut document, 1.0, None, &[label]).unwrap());
        }
        let bytes = crate::DwgWriter::write_to_vec(&document).unwrap();
        let back = crate::DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        for handle in handles {
            assert_eq!(document.native_record(handle).unwrap(), back.native_record(handle).unwrap());
        }
    }
}
