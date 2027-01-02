//! Property sets: named values a user attaches to objects of a drawing.
//!
//! A *definition* (`AEC_PROPERTY_SET_DEF`, listed by name in the dictionary
//! `AEC_PROPERTY_SET_DEFS`) says which properties there are. A *set*
//! (`AecDbPropertySet`) holds the values of one definition for one object; it
//! lies in the dictionary `AEC_PROPERTY_SETS` of the object's extension
//! dictionary. A set stores only the properties that are not automatic: the
//! application works the others out from the object.
//!
//! Records are read in every version their layout covers. New ones are
//! written for drawings from AC1024 on.

use super::record::{add_native_objects, set_native_records, AecClassTag, AecField, AecRecord, AecValue, NewObject};
use super::ToolsetObject;
use crate::error::DxfError;
use crate::objects::{Dictionary, ObjectType};
use crate::types::Handle;
use crate::CadDocument;

const DEFINITIONS: &str = "AEC_PROPERTY_SET_DEFS";
const FORMATS: &str = "AEC_PROPERTY_FORMAT_DEFS";
const SETS: &str = "AEC_PROPERTY_SETS";
/// The version every level of a new record states: the one the application
/// writes today, into drawings of AC1024 too.
const SCHEMA: i16 = 80;

/// A stored value.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PropertyValue {
    Integer(i32),
    Real(f64),
    Text(String),
    Bool(bool),
}

/// The type of a property, as its definition states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PropertyKind {
    Integer,
    Real,
    Text,
    TrueFalse,
    /// A number each new set takes one higher than the last.
    AutoIncrement,
    /// Any other type, by its number.
    Other(i16),
}

impl PropertyKind {
    fn read(number: i32) -> Self {
        match number {
            0 => Self::Integer,
            1 => Self::Real,
            2 => Self::Text,
            3 => Self::TrueFalse,
            4 => Self::AutoIncrement,
            other => Self::Other(other as i16),
        }
    }

    fn number(self) -> i16 {
        match self {
            Self::Integer => 0,
            Self::Real => 1,
            Self::Text => 2,
            Self::TrueFalse => 3,
            Self::AutoIncrement => 4,
            Self::Other(number) => number,
        }
    }

    /// Whether a property of this type can hold `value`.
    pub fn holds(self, value: &PropertyValue) -> bool {
        matches!(
            (self, value),
            (Self::Integer | Self::AutoIncrement, PropertyValue::Integer(_))
                | (Self::Real, PropertyValue::Real(_))
                | (Self::Text, PropertyValue::Text(_))
                | (Self::TrueFalse, PropertyValue::Bool(_))
        )
    }
}

/// One property of a definition.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PropertyDefinition {
    /// What a set names the property by. It never changes and is not reused.
    pub index: i32,
    pub name: String,
    pub description: String,
    pub kind: PropertyKind,
    /// Worked out from the object, so no set stores it.
    pub automatic: bool,
    /// The value a new set starts with; `None` for a list.
    pub default: Option<PropertyValue>,
}

/// A property to add to a definition.
#[derive(Debug, Clone, PartialEq)]
pub struct NewProperty {
    pub name: String,
    pub description: String,
    pub kind: PropertyKind,
    pub default: PropertyValue,
}

/// A property set definition.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PropertySetDefinition {
    pub handle: Handle,
    pub name: String,
    pub description: String,
    /// C++ class names of the objects, or styles, it can be attached to.
    pub applies_to: Vec<String>,
    /// Attached to styles rather than to objects.
    pub to_styles: bool,
    pub properties: Vec<PropertyDefinition>,
}

/// The values of one definition on one object.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PropertySet {
    pub handle: Handle,
    /// The object the set names as its own.
    pub object: Handle,
    pub definition: Handle,
    /// Each stored value with the index of its property.
    pub values: Vec<(i32, PropertyValue)>,
}

/// Every definition of the drawing whose record can be read, in name order.
pub fn property_set_definitions(document: &CadDocument) -> Vec<PropertySetDefinition> {
    let mut list: Vec<_> = named_dictionary(document, DEFINITIONS)
        .into_iter()
        .flat_map(|dictionary| &dictionary.entries)
        .filter_map(|(name, handle)| read_definition(document, name, *handle))
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// One definition of the drawing.
pub fn property_set_definition(document: &CadDocument, definition: Handle) -> Option<PropertySetDefinition> {
    let entries = &named_dictionary(document, DEFINITIONS)?.entries;
    let (name, _) = entries.iter().find(|(_, handle)| *handle == definition)?;
    read_definition(document, name, definition)
}

fn read_definition(document: &CadDocument, name: &str, handle: Handle) -> Option<PropertySetDefinition> {
    let record = record_of(document, handle, "AecDbPropertySetDef")?;
    let body = record.body()?;
    let text = |record: &AecRecord, name| record.text(name).unwrap_or_default().to_string();
    let properties = body
        .items("properties")
        .filter_map(|item| {
            Some(PropertyDefinition {
                index: item.integer("index")?,
                name: text(item, "property"),
                description: text(item, "name"),
                kind: PropertyKind::read(item.integer("kind")?),
                automatic: item.integer("automatic")? != 0,
                default: value_of(item),
            })
        })
        .collect();
    let applies_to = body.all("applies_to").filter_map(|value| match value {
        AecValue::Text(class) => Some(class.clone()),
        _ => None,
    });
    Some(PropertySetDefinition {
        handle,
        name: name.to_string(),
        description: text(body, "name"),
        applies_to: applies_to.collect(),
        to_styles: body.integer("to_styles")? != 0,
        properties,
    })
}

/// The property sets attached to an entity or object, in stored order.
pub fn property_sets(document: &CadDocument, object: Handle) -> Vec<PropertySet> {
    let sets = sets_dictionary(document, object);
    let entries = sets.and_then(|handle| dictionary(document, handle)).into_iter().flat_map(|sets| &sets.entries);
    entries.filter_map(|(_, handle)| read_set(document, *handle)).collect()
}

fn read_set(document: &CadDocument, handle: Handle) -> Option<PropertySet> {
    let record = record_of(document, handle, "AecDbPropertySet")?;
    let body = record.body()?;
    let values = body.items("properties").filter_map(|item| Some((item.integer("index")?, value_of(item)?)));
    Some(PropertySet {
        handle,
        object: body.reference("object").unwrap_or(Handle::NULL),
        definition: body.reference("definition")?,
        values: values.collect(),
    })
}

/// Adds a definition named `name`. `applies_to` holds the C++ class names of
/// the objects it is for.
pub fn add_property_set_definition(
    document: &mut CadDocument,
    name: &str,
    description: &str,
    applies_to: &[&str],
    properties: &[NewProperty],
) -> Result<Handle, DxfError> {
    if name.trim().is_empty() || named_dictionary(document, DEFINITIONS).is_some_and(|d| entry(d, name).is_some()) {
        return Err(invalid(format!("the drawing cannot take a property set definition named {name:?}")));
    }
    if applies_to.is_empty() {
        return Err(invalid("a property set definition has to apply to something"));
    }
    check_names(&[], properties)?;
    let format = standard_format(document)?;
    let items: Vec<_> = (0..).zip(properties).map(|(index, new)| definition_item(index, index, new, format)).collect();
    let mut body = base("AecImpPropertySetDef", 1002, description);
    body.fields.extend(dictionary_level());
    body.fields.extend([
        version(),
        named("last_index", AecValue::Long(properties.len() as i32)),
        named("properties", array(items)),
        unnamed(AecValue::Short(applies_to.len() as i16)),
    ]);
    body.fields.extend(applies_to.iter().map(|class| named("applies_to", AecValue::Text((*class).to_string()))));
    body.fields.extend([
        unnamed(AecValue::Short(3)),
        named("to_styles", AecValue::Bit(false)),
        unnamed(AecValue::Optional(None)),
        unnamed(AecValue::Byte(0)),
    ]);
    let owner = ensure_named_dictionary(document, DEFINITIONS)?;
    let handle = add_one(document, "AEC_PROPERTY_SET_DEF", owner, wrapper("AecDbPropertySetDef", body))?;
    list(document, owner, name, handle);
    Ok(handle)
}

/// Adds properties to a definition, and their default values to every set
/// made from it.
pub fn add_properties(
    document: &mut CadDocument,
    definition: Handle,
    properties: &[NewProperty],
) -> Result<(), DxfError> {
    let mut record = editable(document, definition, "AecDbPropertySetDef")?;
    let known = read_definition(document, "", definition).ok_or_else(unreadable)?;
    check_names(&known.properties, properties)?;
    let first = known.properties.iter().map(|p| p.index + 1).chain(body(&record)?.integer("last_index")).max().unwrap_or(0);
    let format = standard_format(document)?;
    let order = known.properties.len() as i32;
    let items = (0..).zip(properties).map(|(n, new)| definition_item(first + n, order + n, new, format));
    let body = record.body_mut().ok_or_else(unreadable)?;
    edit_items(body, |list| list.extend(items))?;
    body.set("last_index", AecValue::Long(first + properties.len() as i32));
    let mut edits = vec![(definition, record)];
    for set in sets_made_from(document, definition) {
        let mut record = editable(document, set, "AecDbPropertySet")?;
        let items = (0..).zip(properties).map(|(n, new)| value_item(first + n, new.kind, &new.default));
        edit_items(record.body_mut().ok_or_else(unreadable)?, |list| list.extend(items))?;
        edits.push((set, record));
    }
    set_native_records(document, &edits)
}

/// Takes a property out of a definition and out of every set made from it.
pub fn remove_property(document: &mut CadDocument, definition: Handle, index: i32) -> Result<(), DxfError> {
    let mut edits = Vec::new();
    let holders = sets_made_from(document, definition).into_iter().map(|set| (set, "AecDbPropertySet"));
    for (handle, class) in std::iter::once((definition, "AecDbPropertySetDef")).chain(holders) {
        let mut record = editable(document, handle, class)?;
        let mut removed = false;
        edit_items(record.body_mut().ok_or_else(unreadable)?, |list| {
            let before = list.len();
            list.retain(|item| item.integer("index") != Some(index));
            removed = list.len() != before;
        })?;
        if removed {
            edits.push((handle, record));
        } else if handle == definition {
            return Err(invalid("the definition has no such property"));
        }
    }
    set_native_records(document, &edits)
}

/// Adds a class to the ones a definition applies to.
pub fn apply_definition_to(document: &mut CadDocument, definition: Handle, class: &str) -> Result<(), DxfError> {
    let mut record = editable(document, definition, "AecDbPropertySetDef")?;
    let body = record.body_mut().ok_or_else(unreadable)?;
    let last = body.fields.iter().rposition(|field| field.name == "applies_to").ok_or_else(unreadable)?;
    let first = body.fields.iter().position(|field| field.name == "applies_to").ok_or_else(unreadable)?;
    if body.fields[first..=last].iter().any(|field| field.value == AecValue::Text(class.to_string())) {
        return Ok(());
    }
    body.fields.insert(last + 1, named("applies_to", AecValue::Text(class.to_string())));
    body.fields[first - 1].value = AecValue::Short((last - first + 2) as i16);
    set_native_records(document, &[(definition, record)])
}

/// An entity or object that takes a set, with the values that differ from
/// the defaults, by property index.
pub type Attachment = (Handle, Vec<(i32, PropertyValue)>);

/// Attaches a set of `definition` to each object and returns the sets'
/// handles: to all of them, or to none. A property without a value given
/// takes its default; an automatic one is not stored.
pub fn attach_property_sets(
    document: &mut CadDocument,
    definition: Handle,
    objects: &[Attachment],
) -> Result<Vec<Handle>, DxfError> {
    let known = read_definition(document, "", definition).ok_or_else(unreadable)?;
    let mut records = Vec::with_capacity(objects.len());
    for (at, (object, values)) in objects.iter().enumerate() {
        if document.get_entity(*object).is_none() && !document.objects.contains_key(object) {
            return Err(invalid("there is no object to attach the property set to"));
        }
        let twice = objects.iter().take(at).any(|(other, _)| other == object);
        if twice || property_sets(document, *object).iter().any(|set| set.definition == definition) {
            return Err(invalid("the object already has this property set"));
        }
        records.push(wrapper("AecDbPropertySet", set_body(&known, *object, values)?));
    }
    let mut new = Vec::with_capacity(objects.len());
    for ((object, _), record) in objects.iter().zip(records) {
        let extension = document.ensure_extension_dictionary(*object);
        let owner = match sets_dictionary(document, *object) {
            Some(owner) => owner,
            None => {
                let owner = add_dictionary(document, extension, true);
                list(document, extension, SETS, owner);
                owner
            }
        };
        new.push(NewObject { dxf_name: "AecDbPropertySet", owner, record });
    }
    let added = add_native_objects(document, &new)?;
    for (NewObject { owner, .. }, set) in new.iter().zip(&added) {
        let free = |n: &i32| dictionary(document, *owner).is_none_or(|sets| entry(sets, &format!("*A{n}")).is_none());
        let number = (1..).find(free).unwrap_or(1);
        list(document, *owner, &format!("*A{number}"), *set);
    }
    Ok(added)
}

fn set_body(
    definition: &PropertySetDefinition,
    object: Handle,
    values: &[(i32, PropertyValue)],
) -> Result<AecRecord, DxfError> {
    let mut items = Vec::new();
    for property in definition.properties.iter().filter(|property| !property.automatic) {
        let given = values.iter().find(|(index, _)| *index == property.index).map(|(_, value)| value);
        let value = given.or(property.default.as_ref()).filter(|value| property.kind.holds(value));
        let value = value.ok_or_else(|| invalid(format!("the property {:?} cannot be written", property.name)))?;
        items.push(value_item(property.index, property.kind, value));
    }
    let mut body = base("AecImpPropertySet", 1001, "");
    body.fields.extend(dictionary_level());
    body.fields.extend([
        version(),
        named("object", AecValue::Reference(object, 5)),
        named("definition", AecValue::Reference(definition.handle, 5)),
        named("properties", array(items)),
    ]);
    Ok(body)
}

/// Takes a set off the object it is attached to.
pub fn detach_property_set(document: &mut CadDocument, set: Handle) -> Result<(), DxfError> {
    record_of(document, set, "AecDbPropertySet").ok_or_else(unreadable)?;
    let owner = document.objects.get(&set).and_then(toolset).map(|object| object.owner);
    if let Some(ObjectType::Dictionary(sets)) = owner.and_then(|owner| document.objects.get_mut(&owner)) {
        sets.entries.retain(|(_, handle)| *handle != set);
    }
    document.objects.remove(&set);
    Ok(())
}

/// Changes the value of the property `index` in each set: in all, or in none.
pub fn set_property_values(
    document: &mut CadDocument,
    sets: &[Handle],
    index: i32,
    value: &PropertyValue,
) -> Result<(), DxfError> {
    let mut edits = Vec::with_capacity(sets.len());
    for &set in sets {
        let mut record = editable(document, set, "AecDbPropertySet")?;
        let mut done = false;
        edit_items(record.body_mut().ok_or_else(unreadable)?, |list| {
            let Some(item) = list.iter_mut().find(|item| item.integer("index") == Some(index)) else { return };
            let kind = PropertyKind::read(item.integer("kind").unwrap_or(-1));
            done = kind.holds(value) && item.set("value", stored(value).1);
        })?;
        if !done {
            return Err(invalid("the property set has no such property, or one of another type"));
        }
        edits.push((set, record));
    }
    set_native_records(document, &edits)
}

/// Makes each set name the object it is given with: a copied set still names
/// the object it was copied from. All of them, or none.
pub fn set_property_set_objects(document: &mut CadDocument, sets: &[(Handle, Handle)]) -> Result<(), DxfError> {
    let mut edits = Vec::new();
    for &(set, object) in sets {
        let mut record = editable(document, set, "AecDbPropertySet")?;
        if !record.body_mut().ok_or_else(unreadable)?.set("object", AecValue::Reference(object, 5)) {
            return Err(unreadable());
        }
        edits.push((set, record));
    }
    set_native_records(document, &edits)
}

// ---------------------------------------------------------------------------
// Records
// ---------------------------------------------------------------------------

pub(super) fn invalid(message: impl Into<String>) -> DxfError {
    DxfError::Parse(message.into())
}

fn unreadable() -> DxfError {
    invalid("the property set record cannot be read")
}

pub(super) fn toolset(object: &ObjectType) -> Option<&ToolsetObject> {
    object.toolset_record().map(|(_, record)| record)
}

fn record_of(document: &CadDocument, handle: Handle, class: &str) -> Option<AecRecord> {
    let object = toolset(document.objects.get(&handle)?).filter(|object| object.cpp_class_name == class)?;
    object.native_record().ok()
}

fn editable(document: &CadDocument, handle: Handle, class: &str) -> Result<AecRecord, DxfError> {
    record_of(document, handle, class).ok_or_else(unreadable)
}

fn add_one(document: &mut CadDocument, dxf_name: &'static str, owner: Handle, record: AecRecord) -> Result<Handle, DxfError> {
    let added = add_native_objects(document, &[NewObject { dxf_name, owner, record }])?;
    added.first().copied().ok_or_else(unreadable)
}

fn body(record: &AecRecord) -> Result<&AecRecord, DxfError> {
    record.body().ok_or_else(unreadable)
}

fn value_of(item: &AecRecord) -> Option<PropertyValue> {
    Some(match item.get("value")? {
        AecValue::Long(value) => PropertyValue::Integer(*value),
        AecValue::Real(value) => PropertyValue::Real(*value),
        AecValue::Text(value) => PropertyValue::Text(value.clone()),
        AecValue::Bit(value) => PropertyValue::Bool(*value),
        _ => return None,
    })
}

/// Every set of the drawing made from `definition`.
fn sets_made_from(document: &CadDocument, definition: Handle) -> Vec<Handle> {
    let mut sets: Vec<_> = document
        .objects
        .iter()
        .filter(|(_, object)| toolset(object).is_some_and(|object| object.cpp_class_name == "AecDbPropertySet"))
        .filter(|(handle, _)| read_set(document, **handle).is_some_and(|set| set.definition == definition))
        .map(|(handle, _)| *handle)
        .collect();
    sets.sort_by_key(|handle| handle.value());
    sets
}

/// Property names are what a user finds a value by, so they are unique.
fn check_names(known: &[PropertyDefinition], new: &[NewProperty]) -> Result<(), DxfError> {
    let mut names: Vec<String> = known.iter().map(|property| property.name.to_lowercase()).collect();
    for property in new {
        let name = property.name.to_lowercase();
        if name.trim().is_empty() || names.contains(&name) || !property.kind.holds(&property.default) {
            return Err(invalid(format!("the property {:?} cannot be added", property.name)));
        }
        names.push(name);
    }
    Ok(())
}

/// Edits the members of the array `properties` and its count.
fn edit_items(body: &mut AecRecord, edit: impl FnOnce(&mut Vec<AecRecord>)) -> Result<(), DxfError> {
    let mut items: Vec<AecRecord> = body.items("properties").cloned().collect();
    edit(&mut items);
    if body.set("properties", array(items)) { Ok(()) } else { Err(unreadable()) }
}

pub(super) fn named(name: &str, value: AecValue) -> AecField {
    AecField { name: name.to_string(), value }
}

pub(super) fn unnamed(value: AecValue) -> AecField {
    named("", value)
}

pub(super) fn version() -> AecField {
    unnamed(AecValue::Version(SCHEMA))
}

/// An owned object with the fields every one starts with.
pub(super) fn base(class: &str, number: i16, name: &str) -> AecRecord {
    let class_tag = if number == 0 { AecClassTag::Implied } else { AecClassTag::Number(number) };
    let fields = vec![version(), named("name", AecValue::Text(name.to_string()))];
    AecRecord { class_name: class.to_string(), class_tag, fields }
}

/// The level of a record that a dictionary lists: no alternate name, no
/// classifications.
pub(super) fn dictionary_level() -> [AecField; 4] {
    let description = named("description", AecValue::Text(String::new()));
    [version(), description, unnamed(AecValue::Optional(None)), unnamed(AecValue::Byte(0))]
}

/// The database object around a class body.
pub(super) fn wrapper(class: &str, body: AecRecord) -> AecRecord {
    let body = unnamed(AecValue::Optional(Some(Box::new(body))));
    let fields = vec![version(), body, unnamed(AecValue::Optional(None)), version(), version()];
    AecRecord { class_name: class.to_string(), class_tag: AecClassTag::Implied, fields }
}

pub(super) fn array(items: Vec<AecRecord>) -> AecValue {
    let mut array = base("AecImpArray", 0, "");
    array.fields.extend([version(), unnamed(AecValue::Long(items.len() as i32))]);
    array.fields.extend(items.into_iter().map(|item| named("item", AecValue::Optional(Some(Box::new(item))))));
    AecValue::Object(Box::new(array))
}

fn no_unit() -> AecField {
    let mut unit = base("AecUnitType", 0, "");
    unit.fields.extend([version(), unnamed(AecValue::Long(0)), unnamed(AecValue::Short(0))]);
    unnamed(AecValue::Object(Box::new(unit)))
}

/// The type number of a value and the value as a record holds it.
fn stored(value: &PropertyValue) -> (i16, AecValue) {
    match value {
        PropertyValue::Integer(value) => (3, AecValue::Long(*value)),
        PropertyValue::Real(value) => (5, AecValue::Real(*value)),
        PropertyValue::Text(value) => (8, AecValue::Text(value.clone())),
        PropertyValue::Bool(value) => (11, AecValue::Bit(*value)),
    }
}

fn value_item(index: i32, kind: PropertyKind, value: &PropertyValue) -> AecRecord {
    let (number, value) = stored(value);
    let mut item = base("AecProperty", 1006, "");
    item.fields.extend([
        version(),
        named("index", AecValue::Long(index)),
        named("kind", AecValue::Short(kind.number())),
        named("type", AecValue::Short(number)),
        named("value", value),
        unnamed(AecValue::Bit(false)),
        no_unit(),
    ]);
    item
}

fn definition_item(index: i32, order: i32, new: &NewProperty, format: Handle) -> AecRecord {
    let (number, value) = stored(&new.default);
    let mut item = base("AecPropertyDef", 1007, &new.description);
    item.fields.extend([
        version(),
        named("index", AecValue::Long(index)),
        named("property", AecValue::Text(new.name.clone())),
        named("kind", AecValue::Short(new.kind.number())),
        named("automatic", AecValue::Bit(false)),
        named("format", AecValue::Reference(format, 5)),
        named("type", AecValue::Short(number)),
        named("value", value),
        unnamed(AecValue::Bit(false)),
        no_unit(),
        unnamed(AecValue::Text(String::new())),
        unnamed(AecValue::Byte(2)),
        named("order", AecValue::Long(order)),
    ]);
    item
}

/// The data format `Standard`, which every definition can refer to; added
/// with the values the application gives it when the drawing has none.
fn standard_format(document: &mut CadDocument) -> Result<Handle, DxfError> {
    if let Some(handle) = named_dictionary(document, FORMATS).and_then(|formats| entry(formats, "Standard")) {
        return Ok(handle);
    }
    let text = |value: &str| unnamed(AecValue::Text(value.to_string()));
    let short = |value| unnamed(AecValue::Short(value));
    let bit = |value| unnamed(AecValue::Bit(value));
    let mut body = base("AecImpScheduleDataFormat", 1003, "Standard");
    body.fields.extend(dictionary_level());
    body.fields.extend([version(), text(""), text("")]);
    body.fields.extend([0, 2, 3, 0, 2].map(short));
    body.fields.extend([true, true, false, false].map(bit));
    body.fields.extend([unnamed(AecValue::Real(0.0)), short(0), text("?"), text("False"), text("True")]);
    body.fields.extend([short(3), short(0), unnamed(AecValue::Real(1.0)), text("NA"), no_unit(), text("")]);
    body.fields.push(unnamed(AecValue::Long(0)));
    let owner = ensure_named_dictionary(document, FORMATS)?;
    let record = wrapper("AecDbScheduleDataFormat", body);
    let handle = add_one(document, "AEC_SCHEDULE_DATA_FORMAT", owner, record)?;
    list(document, owner, "Standard", handle);
    Ok(handle)
}

// ---------------------------------------------------------------------------
// Dictionaries
// ---------------------------------------------------------------------------

pub(in crate::classes) fn dictionary(document: &CadDocument, handle: Handle) -> Option<&Dictionary> {
    match document.objects.get(&handle)? {
        ObjectType::Dictionary(dictionary) => Some(dictionary),
        _ => None,
    }
}

pub(in crate::classes) fn entry(dictionary: &Dictionary, name: &str) -> Option<Handle> {
    dictionary.entries.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, handle)| *handle)
}

pub(in crate::classes) fn named_dictionary<'a>(document: &'a CadDocument, name: &str) -> Option<&'a Dictionary> {
    dictionary(document, entry(dictionary(document, document.header.named_objects_dict_handle)?, name)?)
}

fn sets_dictionary(document: &CadDocument, object: Handle) -> Option<Handle> {
    let extension = match document.get_entity(object) {
        Some(entity) => entity.common().xdictionary_handle,
        None => document.extension_dictionary_handle(object),
    };
    entry(dictionary(document, extension?)?, SETS).filter(|handle| dictionary(document, *handle).is_some())
}

pub(in crate::classes) fn add_dictionary(document: &mut CadDocument, owner: Handle, hard_owner: bool) -> Handle {
    let mut new = Dictionary::new();
    new.handle = document.allocate_handle();
    new.owner = owner;
    new.hard_owner = hard_owner;
    let handle = new.handle;
    document.objects.insert(handle, ObjectType::Dictionary(new));
    handle
}

pub(in crate::classes) fn ensure_named_dictionary(document: &mut CadDocument, name: &str) -> Result<Handle, DxfError> {
    let root = document.header.named_objects_dict_handle;
    let known = dictionary(document, root).ok_or_else(|| invalid("the drawing has no named objects dictionary"))?;
    if let Some(handle) = entry(known, name) {
        return Ok(handle);
    }
    let handle = add_dictionary(document, root, false);
    list(document, root, name, handle);
    Ok(handle)
}

pub(in crate::classes) fn list(document: &mut CadDocument, owner: Handle, name: &str, handle: Handle) {
    if let Some(ObjectType::Dictionary(owner)) = document.objects.get_mut(&owner) {
        owner.add_entry(name, handle);
    }
}
