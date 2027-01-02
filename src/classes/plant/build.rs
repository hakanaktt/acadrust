//! New piping, steel and P&ID objects in an open drawing, as complete native
//! records.
//!
//! The objects stand by themselves: no connections between parts and no row
//! of a project database belong to them, as a drawing outside a project has it.

use crate::classes::aec::arch::{ensure_layer_as, ArchPlace};
use crate::classes::aec::property_set::{add_dictionary, entry, list};
use crate::classes::aec::record::{add_native_entities, add_native_objects, from_text, quoted, NewObject};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::objects::ObjectType;
use crate::types::{Handle, Vector3};
use crate::CadDocument;

/// What a block stands for in a model of a plant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantBlock {
    /// A valve, flange, elbow or other part between pipes.
    InlinePart,
    Support,
    Equipment,
}

/// The section of a steel member. Sizes are in drawing units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SteelProfile {
    /// An I or H section.
    Wide { depth: f64, width: f64, web: f64, flange: f64 },
    /// A pipe, or a bar with a `wall` of zero.
    Round { diameter: f64, wall: f64 },
    Flat { depth: f64, width: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlantObject {
    /// A pipe along the X axis.
    Pipe { length: f64, diameter: f64 },
    Block { kind: PlantBlock, block: Handle },
    /// A steel member along the Z axis.
    Member { length: f64, profile: SteelProfile },
    /// A plate or grating below the XY plane. `outline` has X and Y.
    Plate { outline: Vec<[f64; 2]>, thickness: f64, grating: bool },
    /// A railing along the X axis, upright along Z.
    Railing { length: f64, height: f64, spacing: f64 },
    /// A footing with its top at the origin.
    Footing { length: f64, width: f64, depth: f64 },
    /// A line of a P&ID through `path`, in drawing coordinates.
    Line { path: Vec<Vector3>, tag: String },
    /// A symbol of a P&ID.
    Symbol { block: Handle, scale: f64, off_page: bool, tag: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewPlantObject {
    pub object: PlantObject,
    pub place: ArchPlace,
}

impl PlantObject {
    /// DXF name, class and layer of the object.
    fn class(&self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Pipe { .. } => ("ACPPPIPE", "AcPpDb3dPipe", "Piping"),
            Self::Block { kind: PlantBlock::InlinePart, .. } => ("ACPPPIPEINLINEASSET", "AcPpDb3dPipeInlineAsset", "Piping"),
            Self::Block { kind: PlantBlock::Support, .. } => ("ACPPSUPPORT", "AcPpDb3dSupport", "Supports"),
            Self::Block { kind: PlantBlock::Equipment, .. } => ("ACPPEQUIPMENT", "AcPpDb3dEquipment", "Equipment"),
            Self::Member { .. } => ("ACPPSTRUCTUREBEAM", "AcPpDb3dStructureMember", "Steel"),
            Self::Plate { grating: false, .. } => ("ACPPSTRUCTUREPLATE", "AcPpDb3dStructurePlate", "Steel"),
            Self::Plate { .. } => ("ACPPSTRUCTUREGRATING", "AcPpDb3dStructureGrating", "Steel"),
            Self::Railing { .. } => ("ACPPSTRUCTURERAILING", "AcPpDb3dStructureRailing", "Steel"),
            Self::Footing { .. } => ("ACPPSTRUCTUREANCHORAGE", "AcPpDb3dStructureAnchorage", "Concrete"),
            Self::Line { .. } => ("SLINE", "AcPpLineSegment", "Process Lines"),
            Self::Symbol { off_page: false, .. } => ("ACPPASSET", "AcPpAsset", "Symbols"),
            Self::Symbol { .. } => ("ACPPDYNAMICOFFPAGE", "AcPpDynamicOffPage", "Symbols"),
        }
    }
}

/// Adds `new` to model space or to `owner` and returns their handles: all of
/// them, or none when one cannot be written.
///
/// `metre` is the number of drawing units to the metre. For drawings from
/// AC1024 on.
pub fn add_plant_objects(
    document: &mut CadDocument,
    metre: f64,
    owner: Option<Handle>,
    new: &[NewPlantObject],
) -> Result<Vec<Handle>, DxfError> {
    if !metre.is_finite() || metre <= 0.0 {
        return Err(invalid("the drawing unit must have a length"));
    }
    let mut entities = Vec::with_capacity(new.len());
    for new in new {
        let (dxf_name, class, layer) = new.object.class();
        let (layer, layer_handle) = ensure_layer_as(document, layer, None)?;
        let mut common = EntityCommon::new();
        common.owner_handle = owner.unwrap_or(document.header.model_space_block_handle);
        common.layer = layer;
        common.layer_handle = Some(layer_handle);
        let text = text(document, metre, new)?;
        entities.push((dxf_name, common, from_text(class, &text, metre)?));
    }
    add_native_entities(document, entities)
}

/// The name that the class `cpp` gives for its application.
pub(in crate::classes) fn application(cpp: &str) -> &'static str {
    // As stored, with its quotes, tabs and runs of spaces.
    if cpp.starts_with("AcPpDb3dStructure") {
        "\"PnP3dStructureObjects|Product Desc:\t Plant 3dPiping |Company:\t\t  Autodesk, Inc |WEB Address:\t  http://www.autodesk.com\""
    } else if cpp.starts_with("AcPpDb3d") {
        "\"PnP3dObjects                            |Product Desc:     Plant 3dPiping                            |Company:          Autodesk, Inc                            |WEB Address:      http://www.autodesk.com\""
    } else {
        "\"PnIDObjects                            |Product Desc:     AutoCAD P&ID                            |Company:          Autodesk, Inc                            |WEB Address:      http://www.autodesk.com/autocadpid\""
    }
}

fn at(v: Vector3) -> String {
    format!("{},{},{}", v.x, v.y, v.z)
}

fn handle(handle: Handle, kind: u8) -> String {
    format!("@{}/{kind}", handle.value())
}

/// An origin and its three axes.
fn frame(origin: Vector3, x: Vector3, y: Vector3, z: Vector3) -> String {
    format!("({} {} {} {})", at(origin), at(x), at(y), at(z))
}

/// What every steel part starts with.
fn steel(material: &str) -> String {
    format!(r#"3 9 1 0 1 1 0 0 0 0 0 "@" "" "@" "{material}" """#)
}

/// A section in the frame `frame`. `kind` is the form, `sizes` what it takes.
#[expect(clippy::too_many_arguments, reason = "each is one value of the stored section")]
fn shape(kind: i32, frame: &str, sizes: &[f64], catalog: i32, rule: i32, name: &str, material: &str, family: &str) -> String {
    let numbers: String = sizes.iter().map(|size| format!("{size} ")).collect();
    format!(
        r#"(10 {kind} 1 {frame} 4 0,0,0 0,0,0 ({} {numbers}0 1 7 {} {catalog} 79 0 0 1 0,0,0 {rule} -1 -1 -1 0 1 {} ","
        "{material}" "" "" "@@@@@=-@" "{family}"))"#,
        sizes.len(),
        ["0"; 19].join(" "),
        quoted(name)
    )
}

/// The section of a round rail or post.
fn tube(frame: &str, diameter: f64, wall: f64) -> String {
    let name = format!("Pipe {} x {}", short(diameter), short(wall));
    shape(4, frame, &[diameter, wall], 0, 3, &name, "", "Pipe")
}

fn text(document: &mut CadDocument, metre: f64, new: &NewPlantObject) -> Result<String, DxfError> {
    let ArchPlace { origin, x_axis: x, y_axis: y, z_axis: z } = new.place;
    /// A part without ports: what it joins is not known.
    const PART: &str = "0 0 0 0,0,0";
    Ok(match &new.object {
        PlantObject::Pipe { length, diameter } => {
            format!("65794 {PART} {} {} {} 0 0 0 0 @0", at(origin), at(origin + x * *length), diameter / 2.0)
        }
        PlantObject::Block { kind, block } => {
            let (placed, block) = (format!("{} {} {}", at(origin), at(x), at(z)), handle(*block, 5));
            match kind {
                PlantBlock::InlinePart => format!("66050 {PART} 0 {placed} 0 {block}"),
                PlantBlock::Support => format!("258 {PART} {placed} {block}"),
                PlantBlock::Equipment => format!("258 {PART} {placed} {block} 0"),
            }
        }
        PlantObject::Member { length, profile } => {
            let (kind, sizes, name, family) = match *profile {
                SteelProfile::Wide { depth, width, web, flange } => {
                    (1, vec![depth, width, web, flange, 0.0], format!("I {} x {}", short(depth), short(width)), "I")
                }
                SteelProfile::Round { diameter, wall } if wall > 0.0 => {
                    (4, vec![diameter, wall], format!("Pipe {} x {}", short(diameter), short(wall)), "Pipe")
                }
                SteelProfile::Round { diameter, .. } => (4, vec![diameter, 0.0], format!("Round {}", short(diameter)), "Round"),
                SteelProfile::Flat { depth, width } => {
                    (5, vec![depth, width, 0.0, 0.0, 0.0], format!("Flat {} x {}", short(depth), short(width)), "Flat Shapes")
                }
            };
            let end = origin + z * *length;
            let start = frame(origin, x, y, z);
            format!(
                "{} 5 {} {} 0,0,0 0,0,0 {start} {} {} 0 0 0 0 0 2 0 0 0",
                steel("S235"),
                at(origin),
                at(end),
                frame(end, x, y, z),
                shape(kind, &start, &sizes, 0, 3, &name, "S235", family)
            )
        }
        PlantObject::Plate { outline, thickness, grating } => {
            if outline.len() < 3 {
                return Err(invalid("a plate needs three corners"));
            }
            // The outline is stored with its Y axis turned down: where it
            // starts, each side, and back to the start.
            let mut sizes = Vec::new();
            for (k, [px, py]) in outline.iter().chain(outline.first()).enumerate() {
                sizes.extend([if k == 0 { 0.0 } else { 1.0 }, *px, -py]);
            }
            let low = origin - z * *thickness;
            let down = Vector3::new(-y.x, -y.y, -y.z);
            let (bottom, top) = (frame(low, x, down, z), frame(origin, x, down, z));
            let outline = shape(-1, if *grating { &bottom } else { &top }, &sizes, 50004, 3, "Plate", "", "Plate");
            let name = if *grating { "Gr." } else { "Pl." };
            let own = if *grating { r#" 1 5 0 "SQUARE""# } else { "" };
            format!("{} 7 {bottom} {top} {outline} 0 0 \"{name}\"{own}", steel("S235"))
        }
        PlantObject::Railing { length, height, spacing } => {
            // A pipe for posts and rails, a flat for the toe plate.
            let (pipe, wall) = (0.0424 * metre, 0.0032 * metre);
            let first = (0.25 * metre).min(length / 2.0);
            let between = length - 2.0 * first;
            let bays = (between / spacing).ceil().clamp(1.0, 1000.0);
            let posts: Vec<f64> = (0..=bays as usize).map(|k| first + between * k as f64 / bays).collect();
            let list = posts.iter().map(|post| short(*post)).collect::<Vec<_>>().join(",");
            let back = Vector3::new(-y.x, -y.y, -y.z);
            let rail = |up: f64| frame(origin + z * up, back, z, x);
            let post = frame(origin + x * posts[posts.len() - 1], Vector3::new(-x.x, -x.y, -x.z), back, z);
            let middle = height / 2.0;
            let toe = frame(origin + back * (pipe / 2.0 + 0.0025 * metre) + z * (0.07 * metre), back, z, x);
            let toe = shape(5, &toe, &[0.1 * metre, 0.005 * metre, 0.0, 0.0, 0.0], 1, 3, "Flat 0.1 x 0.005", "", "Flat Shapes");
            let half = pipe / 2.0;
            format!(
                "{} 6 \"{list}\" {spacing} {length} {first} {first} 0 {middle} {height} {} {} {} 0 0 0 0 {} {} {} 0 0
                0.2m {half} {half} {half} {half} 0 1 {toe} -1 0.2m 0.12m 1",
                steel("----"),
                frame(origin, x, z, back),
                frame(origin, back, z, x),
                frame(origin + x * *length, back, z, x),
                tube(&post, pipe, wall),
                tube(&rail(height - half), pipe, wall),
                tube(&rail(middle), pipe, wall),
            )
        }
        PlantObject::Footing { length, width, depth } => {
            format!("{} 0 {length} {width} {depth} {} {} {} {}", steel("CONCRETE"), at(origin), at(x), at(y), at(z))
        }
        PlantObject::Line { path, tag } => {
            if path.len() < 2 {
                return Err(invalid("a line needs two points"));
            }
            let style = style(document, metre, "ACPPLINESTYLE", "AcPpLineStyle", "Primary Style", Handle::NULL, "")?;
            let pieces = path.len() - 1;
            let points: String = path.iter().map(|p| format!("{} ", at(*p))).collect();
            let none = |count: usize| "0 ".repeat(count);
            format!(
                "9 {0} {points}{0} {1}{pieces} {2}{2}0 0 0 0 @0 0 0 0 @0/4 @0/4 -1 0 0 1 \"Primary\" {3} {4} @0",
                path.len(),
                none(path.len()),
                none(pieces),
                quoted(tag),
                handle(style, 5)
            )
        }
        PlantObject::Symbol { block, scale, off_page, tag } => {
            let record = document.block_records.iter().find(|record| record.handle == *block);
            let name = record.map(|record| record.name.clone()).ok_or_else(|| invalid("no such block"))?;
            let (dxf_name, class) = if *off_page {
                ("ACPPOFFPAGECONNECTORSTYLE", "AcPpOffPageConnectorStyle")
            } else {
                ("ACPPASSETSTYLE", "AcPpAssetStyle")
            };
            let style = style(document, metre, dxf_name, class, &format!("{name} Style"), *block, &name)?;
            // Its box is not worked out, which its first and last corner say
            // by lying the wrong way round.
            const BOX: &str = "100000000000000000000,100000000000000000000,100000000000000000000
                -100000000000000000000,-100000000000000000000,-100000000000000000000";
            let (kind, word, own) = if *off_page { (3, "OffPageConnector", " 1 1 1") } else { (1, "EngineeringItems", "") };
            format!(
                "7 {} {} {} {BOX} {kind} 0 \"{word}\" {} {} @0 0 0 -1 0 0 @0/4 {} 0 0 {} {scale} {scale} {scale} 0 0,0,0 0,0,0{own}",
                at(origin),
                at(x),
                at(z),
                quoted(tag),
                handle(style, 5),
                handle(*block, 5),
                if *off_page { -1 } else { 1 }
            )
        }
    })
}

/// A style of the P&ID objects, listed as `name`. The styles are in a
/// dictionary of their own within the one of this toolset.
fn style(
    document: &mut CadDocument,
    metre: f64,
    dxf_name: &'static str,
    class: &str,
    name: &str,
    block: Handle,
    block_name: &str,
) -> Result<Handle, DxfError> {
    let root = document.header.named_objects_dict_handle;
    let own = ensure_dictionary(document, root, "Autodesk_PNP")?;
    let styles = ensure_dictionary(document, own, "PNP_STYLES")?;
    if let Some(ObjectType::Dictionary(listed)) = document.objects.get(&styles) {
        if let Some(known) = entry(listed, name) {
            return Ok(known);
        }
    }
    let (layer, linetype) = (document.layers.get("0"), document.line_types.get("ByLayer"));
    let layer = handle(layer.map_or(Handle::NULL, |layer| layer.handle), 5);
    let linetype = handle(linetype.map_or(Handle::NULL, |linetype| linetype.handle), 5);
    let kind = match class {
        "AcPpLineStyle" => 2,
        "AcPpOffPageConnectorStyle" => 1,
        _ => 0,
    };
    let common = format!(r##"{} "" #C0000000 1 -1 {kind} "ByColor" {layer} {linetype} 0 0 0 1 1"##, quoted(name));
    let text = if block.is_null() {
        format!(r#"{common} 0 0 3 1 1 1 0 "" "" @0 @0 @0"#)
    } else {
        let own = if kind == 1 { " 2" } else { "" };
        format!(r#"{common} 1 0 3 0 0 0 0 1 0 {} "$(PROJSYMBOLSTYLE)" {} @0{own}"#, quoted(block_name), handle(block, 5))
    };
    let record = from_text(class, &text, metre)?;
    let added = add_native_objects(document, &[NewObject { dxf_name, owner: styles, record }])?;
    let added = added.first().copied().ok_or_else(|| invalid("the style was not added"))?;
    list(document, styles, name, added);
    Ok(added)
}

/// The dictionary `name` of the dictionary `parent`, added when there is none.
fn ensure_dictionary(document: &mut CadDocument, parent: Handle, name: &str) -> Result<Handle, DxfError> {
    let Some(ObjectType::Dictionary(listed)) = document.objects.get(&parent) else {
        return Err(invalid("no dictionary to list a style in"));
    };
    if let Some(known) = entry(listed, name) {
        return Ok(known);
    }
    let handle = add_dictionary(document, parent, false);
    list(document, parent, name, handle);
    Ok(handle)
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
        let member = |profile| PlantObject::Member { length: 3.0, profile };
        let outline = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 0.5]];
        let symbol = |off_page| PlantObject::Symbol { block: block_handle, scale: 1.0, off_page, tag: "V-1".into() };
        let block = |kind| PlantObject::Block { kind, block: block_handle };
        let objects = [
            PlantObject::Pipe { length: 2.0, diameter: 0.1 },
            block(PlantBlock::InlinePart),
            block(PlantBlock::Support),
            block(PlantBlock::Equipment),
            member(SteelProfile::Wide { depth: 0.2, width: 0.1, web: 0.006, flange: 0.009 }),
            member(SteelProfile::Round { diameter: 0.1, wall: 0.005 }),
            member(SteelProfile::Flat { depth: 0.1, width: 0.01 }),
            PlantObject::Plate { outline: outline.clone(), thickness: 0.02, grating: false },
            PlantObject::Plate { outline, thickness: 0.03, grating: true },
            PlantObject::Railing { length: 4.0, height: 1.1, spacing: 1.5 },
            PlantObject::Footing { length: 0.6, width: 0.6, depth: 0.4 },
            PlantObject::Line { path: vec![Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y], tag: "L-1".into() },
            symbol(false),
            symbol(true),
        ];
        let new = objects.map(|object| NewPlantObject { object, place });
        let handles = add_plant_objects(&mut document, 1.0, None, &new).unwrap();
        let bytes = crate::DwgWriter::write_to_vec(&document).unwrap();
        let back = crate::DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        for handle in handles {
            assert_eq!(document.native_record(handle).unwrap(), back.native_record(handle).unwrap());
        }
    }
}
