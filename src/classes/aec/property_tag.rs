//! Property tags: text in the drawing that shows the values of an object's
//! property sets.
//!
//! A tag is a multi-view block reference with attributes. The tag of an
//! attribute names what it shows, `SET:PROPERTY`; its text is the value. The
//! anchor the reference owns (`AEC_ANCHOR_EXTENDED_TAG_TO_ENT`, or
//! `AEC_ANCHOR_TAG_TO_ENT`) points at the object. The texts are stored, so
//! whoever changes a value also writes the tags of its object
//! ([`set_property_tag_texts`]).
//!
//! Tags are read in every version their layouts cover. New ones are written
//! for drawings from AC1024 on.

use super::property_set::{
    array, base, dictionary, dictionary_level, ensure_named_dictionary, entry, invalid, list, named, named_dictionary,
    toolset, unnamed, version, wrapper,
};
use super::record::{add_native_entities, add_native_objects, set_native_records, AecRecord, AecValue, NewObject};
use super::AecPlacement;
use crate::entities::{AttributeDefinition, EntityCommon, EntityType};
use crate::error::DxfError;
use crate::types::{Color, Handle, Vector3};
use crate::CadDocument;

const REPRESENTATIONS: &str = "AEC_DISP_REPS";
const REPRESENTATION: &str = "AecDbDispRepMvBlockRef";
const BLOCKS: &str = "AEC_MVBLOCK_DEFS";
/// A view that shows the same block from every direction.
const ALL_DIRECTIONS: i16 = 127;
const SOFT_POINTER: u8 = 4;
const HARD_OWNER: u8 = 3;
const HARD_POINTER: u8 = 5;

/// One text of a tag.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TagAttribute {
    /// What it shows, as `SET:PROPERTY` in capitals.
    pub tag: String,
    pub text: String,
}

/// A tag and the object whose values it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PropertyTag {
    pub handle: Handle,
    pub object: Handle,
    pub attributes: Vec<TagAttribute>,
}

/// A tag to add.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPropertyTag {
    /// The object it is for.
    pub object: Handle,
    /// The space, layer and properties of the reference. A null owner is
    /// model space.
    pub common: EntityCommon,
    pub origin: Vector3,
    pub scale: f64,
    /// Any GUID in braces that no other object of the drawing has.
    pub identifier: String,
    /// The text of each attribute, by its tag. Others show their default.
    pub texts: Vec<TagAttribute>,
}

/// Every tag of the drawing whose records can be read, in handle order.
pub fn property_tags(document: &CadDocument) -> Vec<PropertyTag> {
    let mut tags: Vec<_> = document
        .entities()
        .filter_map(|entity| {
            let record = tag_record(entity)?;
            let object = tagged(document, &record)?;
            Some(PropertyTag { handle: entity.common().handle, object, attributes: attributes(&record) })
        })
        .collect();
    tags.sort_by_key(|tag| tag.handle.value());
    tags
}

fn tag_record(entity: &EntityType) -> Option<AecRecord> {
    let EntityType::Extended(extended) = entity else { return None };
    let (_, data) = extended.data.toolset_record()?;
    (data.dxf_name == "AEC_MVBLOCK_REF").then(|| data.native_record().ok())?
}

/// The object the anchor of a multi-view block reference points at, when the
/// anchor is one of a tag.
fn tagged(document: &CadDocument, reference: &AecRecord) -> Option<Handle> {
    let anchor = toolset(document.objects.get(&reference.body()?.reference("anchor")?)?)?;
    if !matches!(anchor.dxf_name.as_str(), "AEC_ANCHOR_EXTENDED_TAG_TO_ENT" | "AEC_ANCHOR_TAG_TO_ENT") {
        return None;
    }
    anchor.native_record().ok()?.body()?.reference("target").filter(|target| !target.is_null())
}

/// The attributes of a multi-view block reference, over all its views.
fn attributes(reference: &AecRecord) -> Vec<TagAttribute> {
    let views = reference.body().into_iter().flat_map(|body| body.items("views"));
    let held = views.flat_map(|view| view.items("attributes"));
    let read = |item: &AecRecord| {
        Some(TagAttribute { tag: item.text("tag")?.to_string(), text: item.text("text")?.to_string() })
    };
    held.filter_map(read).collect()
}

/// Writes texts into tags: each into the attributes of that tag name of one
/// reference. All of them, or none. Attributes a tag lacks are left out.
pub fn set_property_tag_texts(
    document: &mut CadDocument,
    changes: &[(Handle, Vec<TagAttribute>)],
) -> Result<(), DxfError> {
    let mut edits = Vec::with_capacity(changes.len());
    for (handle, texts) in changes {
        let mut record = document.get_entity(*handle).and_then(tag_record).ok_or_else(|| invalid("the tag cannot be read"))?;
        let body = record.body_mut().ok_or_else(|| invalid("the tag cannot be read"))?;
        for view in items_mut(body, "views") {
            for item in items_mut(view, "attributes") {
                let new = item.text("tag").and_then(|tag| texts.iter().find(|new| new.tag.eq_ignore_ascii_case(tag)));
                if let Some(new) = new {
                    item.set("text", AecValue::Text(new.text.clone()));
                }
            }
        }
        edits.push((*handle, record));
    }
    set_native_records(document, &edits)
}

/// The members of the array `name` of `record`, to be changed in place.
fn items_mut<'a>(record: &'a mut AecRecord, name: &str) -> Vec<&'a mut AecRecord> {
    let array = record.fields.iter_mut().find(|field| field.name == name).map(|field| &mut field.value);
    let Some(AecValue::Object(array)) = array else { return Vec::new() };
    let members = array.fields.iter_mut().filter(|field| field.name == "item");
    members
        .filter_map(|field| match &mut field.value {
            AecValue::Optional(Some(item)) => Some(&mut **item),
            _ => None,
        })
        .collect()
}

/// Places a tag for each object: all of them, or none. The multi-view block
/// `name` shows `block`, whose visible attribute definitions become the
/// attributes; it is made when the drawing has none of the name.
pub fn add_property_tags(
    document: &mut CadDocument,
    name: &str,
    block: Handle,
    tags: Vec<NewPropertyTag>,
) -> Result<Vec<Handle>, DxfError> {
    if tags.iter().any(|tag| document.get_entity(tag.object).is_none()) {
        return Err(invalid("there is no object to tag"));
    }
    let shown = shown_attributes(document, block)?;
    let definition = ensure_definition(document, name, block)?;
    let mut anchors = Vec::with_capacity(tags.len());
    let mut entities = Vec::with_capacity(tags.len());
    for tag in tags {
        let mut common = tag.common.clone();
        common.handle = document.allocate_handle();
        let placement = document.get_entity(tag.object).and_then(placement);
        anchors.push(anchor(common.handle, tag.object, placement));
        entities.push((common, tag));
    }
    let anchors = add_native_objects(document, &anchors)?;
    let new = entities.into_iter().zip(&anchors).map(|((common, tag), anchor)| {
        let record = reference(&tag, *anchor, definition, block, &shown);
        ("AEC_MVBLOCK_REF", common, record)
    });
    let added = add_native_entities(document, new.collect());
    if added.is_err() {
        for anchor in anchors {
            document.objects.remove(&anchor);
        }
    }
    added
}

/// Where an AEC object stands; other entities state no such frame.
fn placement(entity: &EntityType) -> Option<AecPlacement> {
    let EntityType::Extended(extended) = entity else { return None };
    extended.data.toolset_record()?.1.decode().placement
}

/// The anchor of the tag `owner`. The extended one repeats the frame the
/// object stands in, so an object without one takes the plain form.
fn anchor(owner: Handle, object: Handle, placement: Option<AecPlacement>) -> NewObject {
    let extended = placement.is_some();
    let (class, number) =
        if extended { ("AecImpAnchorExtendedTagToEnt", 1019) } else { ("AecImpAnchorTagToEnt", 1000) };
    let mut body = base(class, number, "");
    body.fields.extend([
        version(),
        version(),
        unnamed(AecValue::Long(1)),
        unnamed(AecValue::Byte(0)),
        named("target", AecValue::Reference(object, SOFT_POINTER)),
        unnamed(AecValue::Short(5)),
        version(),
    ]);
    if let Some(frame) = placement {
        body.fields.push(version());
        body.fields.extend([frame.origin, frame.x_axis, frame.y_axis, frame.z_axis].map(|p| unnamed(AecValue::Point(p))));
        body.fields.push(unnamed(AecValue::Byte(1)));
    }
    let (dxf_name, class) = if extended {
        ("AEC_ANCHOR_EXTENDED_TAG_TO_ENT", "AecDbAnchorExtendedTagToEnt")
    } else {
        ("AEC_ANCHOR_TAG_TO_ENT", "AecDbAnchorTagToEnt")
    };
    let mut record = wrapper(class, body);
    record.fields.push(version());
    if extended {
        record.fields.push(version());
    }
    NewObject { dxf_name, owner, record }
}

/// The settings a multi-view block keeps for spaces it may bound.
fn bound_spaces(setting: i16) -> AecValue {
    let mut item = base("AecOverrideCanBoundSpaces", 196, "");
    item.fields.extend([version(), version(), unnamed(AecValue::Short(setting))]);
    let AecValue::Object(mut list) = array(vec![item]) else { return AecValue::Optional(None) };
    list.class_tag = super::record::AecClassTag::Number(45);
    AecValue::Optional(Some(list))
}

/// A database object around `body`, with `levels` class levels of its own.
fn with_overrides(class: &str, body: AecRecord, setting: i16, levels: usize) -> AecRecord {
    let mut record = wrapper(class, body);
    record.fields.truncate(3);
    record.fields[2].value = bound_spaces(setting);
    record.fields.extend((0..levels).map(|_| version()));
    record
}

/// An attribute as every tag of a block starts with it.
struct Shown {
    tag: String,
    default: String,
    item: AecRecord,
}

fn shown_attributes(document: &CadDocument, block: Handle) -> Result<Vec<Shown>, DxfError> {
    let record = document.block_records.iter().find(|record| record.handle == block);
    let record = record.ok_or_else(|| invalid("the tag names no block"))?;
    let mut shown = Vec::new();
    for handle in &record.entity_handles {
        let Some(EntityType::AttributeDefinition(definition)) = document.get_entity(*handle) else { continue };
        if definition.flags.invisible || definition.flags.constant {
            continue;
        }
        shown.push(Shown {
            tag: definition.tag.clone(),
            default: definition.default_value.clone(),
            item: attribute(document, definition)?,
        });
    }
    if shown.is_empty() {
        return Err(invalid("the block of the tag has no attribute to show"));
    }
    Ok(shown)
}

fn attribute(document: &CadDocument, definition: &AttributeDefinition) -> Result<AecRecord, DxfError> {
    // The order of these three in the record is not known: every one seen is 0.
    if [definition.thickness, definition.rotation, definition.oblique_angle].iter().any(|value| *value != 0.0) {
        return Err(invalid("an attribute of a tag cannot be turned, slanted or thick"));
    }
    let common = &definition.common;
    let layer = document.layers.get(&common.layer).map(|layer| layer.handle);
    let linetype = if common.linetype.is_empty() { "ByLayer" } else { &common.linetype };
    let linetype = document.line_types.get(linetype).map(|linetype| linetype.handle);
    let style = document.text_styles.get(&definition.text_style).map(|style| style.handle);
    let known = |handle: Option<Handle>, what: &str| {
        let handle = handle.ok_or_else(|| invalid(format!("the drawing has no {what} an attribute of the tag uses")))?;
        Ok::<_, DxfError>(AecValue::Reference(handle, HARD_POINTER))
    };
    let color = match common.color {
        Color::ByLayer => 0xC000_0000,
        Color::ByBlock => 0xC100_0000,
        Color::Index(index) => 0xC300_0000 | u32::from(index),
        Color::Rgb { r, g, b } => u32::from_be_bytes([0xC2, r, g, b]),
        _ => 0xC000_0000,
    };
    let bit = |value| unnamed(AecValue::Bit(value));
    let mut item = base("AecMvBlockAttribute", 109, "");
    item.fields.extend([
        version(),
        named("prompt", AecValue::Text(definition.prompt.clone())),
        named("layer", known(layer, "layer")?),
        named("color", AecValue::Color(0, color as i32, 0, Vec::new())),
        named("linetype", known(linetype, "linetype")?),
        named("horizontal", AecValue::Byte(definition.horizontal_alignment as u8)),
        named("vertical", AecValue::Byte(definition.vertical_alignment as u8)),
        named("insertion", AecValue::Point(definition.insertion_point)),
        named("alignment", AecValue::Point(definition.alignment_point)),
        named("normal", AecValue::Point(definition.normal)),
        unnamed(AecValue::Real(0.0)),
        unnamed(AecValue::Real(0.0)),
        unnamed(AecValue::Real(0.0)),
        named("height", AecValue::Real(definition.height)),
        named("width_factor", AecValue::Real(definition.width_factor)),
        named("text", AecValue::Text(definition.default_value.clone())),
        named("style", known(style, "text style")?),
        bit(false),
        bit(false),
        named("tag", AecValue::Text(definition.tag.clone())),
        bit(false),
        unnamed(AecValue::Short(0)),
        unnamed(AecValue::Short(-1)),
        unnamed(AecValue::Real(1.0)),
        unnamed(AecValue::Short(0)),
        unnamed(AecValue::Reference(Handle::NULL, HARD_POINTER)),
    ]);
    Ok(item)
}

fn reference(tag: &NewPropertyTag, anchor: Handle, definition: Handle, block: Handle, shown: &[Shown]) -> AecRecord {
    let filled = shown.iter().map(|shown| {
        let given = tag.texts.iter().find(|given| given.tag.eq_ignore_ascii_case(&shown.tag));
        let mut item = shown.item.clone();
        item.set("text", AecValue::Text(given.map_or(&shown.default, |given| &given.text).clone()));
        item
    });
    let mut view = base("AecMvBlockViewInstance", 112, "");
    view.fields.extend([
        version(),
        named("block", AecValue::Reference(block, HARD_POINTER)),
        named("offset", AecValue::Point(Vector3::ZERO)),
        named("attributes", array(filled.collect())),
    ]);
    let mut body = base("AecImpMvBlockRef", 87, "");
    body.fields.extend([
        version(),
        unnamed(AecValue::Short(0)),
        unnamed(AecValue::Byte(1)),
        unnamed(AecValue::Optional(None)),
        version(),
        named("origin", AecValue::Point(tag.origin)),
        named("x_axis", AecValue::Point(Vector3::UNIT_X)),
        named("y_axis", AecValue::Point(Vector3::UNIT_Y)),
        named("z_axis", AecValue::Point(Vector3::UNIT_Z)),
        named("identifier", AecValue::Text(tag.identifier.clone())),
        named("anchor", AecValue::Reference(anchor, HARD_OWNER)),
        version(),
        named("definition", AecValue::Reference(definition, HARD_POINTER)),
        named("x_scale", AecValue::Real(tag.scale)),
        named("y_scale", AecValue::Real(tag.scale)),
        named("z_scale", AecValue::Real(tag.scale)),
        version(),
        named("views", array(vec![view])),
        unnamed(AecValue::Real(1000.0)),
        unnamed(AecValue::Real(1.0)),
    ]);
    with_overrides("AecDbMvBlockRef", body, 2, 3)
}

/// The multi-view block `name`, which shows `block` from every direction.
fn ensure_definition(document: &mut CadDocument, name: &str, block: Handle) -> Result<Handle, DxfError> {
    if let Some(known) = named_dictionary(document, BLOCKS).and_then(|blocks| entry(blocks, name)) {
        let record = document.objects.get(&known).and_then(toolset).and_then(|object| object.native_record().ok());
        let shows = |record: &AecRecord| {
            let mut representations = record.body()?.items("representations").flat_map(|item| item.items("views"));
            representations.any(|view| view.reference("block") == Some(block)).then_some(())
        };
        return match record.as_ref().and_then(shows) {
            Some(()) => Ok(known),
            None => Err(invalid(format!("the multi-view block {name:?} shows another block"))),
        };
    }
    let representation = ensure_representation(document)?;
    let mut view = base("AecMvBlockViewDefinition", 111, "");
    view.fields.extend([
        version(),
        named("block", AecValue::Reference(block, HARD_POINTER)),
        named("directions", AecValue::Short(ALL_DIRECTIONS)),
    ]);
    let mut shown = base("AecMvBlockDispRepDef", 110, "");
    shown.fields.extend([
        version(),
        named("representation", AecValue::Reference(representation, HARD_POINTER)),
        named("views", array(vec![view])),
    ]);
    let mut body = base("AecImpMvBlockDef", 86, "");
    body.fields.extend(dictionary_level());
    body.fields.extend([
        version(),
        named("representations", array(vec![shown])),
        unnamed(AecValue::Bit(true)),
        unnamed(AecValue::Reference(Handle::NULL, HARD_POINTER)),
    ]);
    let owner = ensure_named_dictionary(document, BLOCKS)?;
    let record = with_overrides("AecDbMvBlockDef", body, 1, 2);
    add_listed(document, "AEC_MVBLOCK_DEF", owner, name, record)
}

/// The general display representation of multi-view blocks.
fn ensure_representation(document: &mut CadDocument) -> Result<Handle, DxfError> {
    if let Some(known) = named_dictionary(document, REPRESENTATIONS).and_then(|known| entry(known, REPRESENTATION)) {
        return Ok(known);
    }
    let mut body = base("AecImpDictRecord", 52, "");
    body.fields.extend(dictionary_level());
    let mut record = wrapper(REPRESENTATION, body);
    record.fields.extend([
        unnamed(AecValue::Bit(true)),
        named("properties", AecValue::Reference(Handle::NULL, HARD_POINTER)),
        unnamed(AecValue::Text(String::new())),
        unnamed(AecValue::Bit(false)),
        version(),
    ]);
    let owner = ensure_named_dictionary(document, REPRESENTATIONS)?;
    add_listed(document, "AEC_DISP_REP_MVBLOCK_REF", owner, REPRESENTATION, record)
}

fn add_listed(
    document: &mut CadDocument,
    dxf_name: &'static str,
    owner: Handle,
    name: &str,
    record: AecRecord,
) -> Result<Handle, DxfError> {
    debug_assert!(dictionary(document, owner).is_some(), "the owner lists what it owns");
    let added = add_native_objects(document, &[NewObject { dxf_name, owner, record }])?;
    let handle = added.first().copied().ok_or_else(|| invalid("nothing was added"))?;
    list(document, owner, name, handle);
    Ok(handle)
}
