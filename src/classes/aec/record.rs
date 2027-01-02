//! Complete reading and writing of Arch and MEP class bodies.
//!
//! [`ToolsetEntity::native_record`] and [`ToolsetObject::native_record`] read
//! a class body into an [`AecRecord`]: every value of every class level, in
//! stored order. [`set_native_record`] writes an edited one back. A record is
//! returned only when its layout accounts for all of its bits, texts and
//! references; anything else is an error and the record stays as stored.
//!
//! The layouts are in `records.txt`, one class level per line:
//! `Class ids < Base = fields`. A level starts with the fields of its base.
//!
//! | Notation | Meaning |
//! |---|---|
//! | `v` | version number of the level |
//! | `B` `C` `S` `L` | bit, byte, bit short, bit long |
//! | `D` `P` `Q` | bit double, three bit doubles, two raw doubles |
//! | `T` `H` `K` | text, reference, colour |
//! | `*` | optional object of any class: a bit, then its class number or name |
//! | `*Class` | optional object of the given class: a bit, then the object |
//! | `&Class` | object of the given class |
//! | `[n ...]` | repeated as many times as the field `n` says |
//! | `?test{ ... }{ ... }` | depends on a test; the second part is optional |
//! | `!` | a form the layouts do not cover |
//!
//! A field that something refers to, or whose meaning is known, has its name
//! before a colon. In a test, `v` is the version of the level, `V` the last
//! version read, `L` the class number of the object the level belongs to;
//! `,` is "and", `|` is "or" and binds weaker.
//!
//! The order and types of the fields were cross-checked with LibreDWG's
//! published description of these classes and then against real records: a
//! class is listed once records of it were read to their last bit.
//!
//! No record of these entities was at hand, so their layouts rest on the
//! published description alone: curtain walls and their units, zones, and the
//! mass elements other than boxes, pyramids, arches, cylinders, extrusions and
//! revolutions. Bodies that are stored as modeler data (mass elements of free
//! form, spaces drawn from a body) have no published description and stay as
//! stored.
//!
//! A run of unnamed `B` at the end of a level is a part whose bits are the same
//! in every record seen, so that its fields cannot be told apart. A record that
//! differs there does not read, and stays as stored.

#[cfg(feature = "arch")]
mod text;

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use super::decode::{open_entity, open_entity_encoded, open_object, open_object_encoded};
use super::{ToolsetEntity, ToolsetObject};
use crate::classes::{DxfClass, ProxyFlags, Toolset};
use crate::entities::{EntityCommon, EntityType, ExtendedEntity, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
use crate::io::dwg::dwg_stream_writers::bit_writer::DwgBitWriter;
use crate::io::dwg::dwg_stream_writers::object_writer::native_aec::NewClassBody;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dxf::code_page::{dwg_code_page_index, encoding_from_dwg_code_page, LegacyEncoding};
use crate::objects::{ObjectType, ProxyObjectReference, ProxyPayload, ProxyReferenceKind};
use crate::types::{Color, DxfVersion, Handle, Vector2, Vector3};
use crate::CadDocument;

#[cfg(feature = "arch")]
pub(super) use text::from_text;

/// A stored object: its class and its values in stored order.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AecRecord {
    pub class_name: String,
    /// How the record names the class of an owned object.
    pub class_tag: AecClassTag,
    pub fields: Vec<AecField>,
}

/// How a record states the class of an owned object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AecClassTag {
    /// The place it is stored at decides the class; nothing is written.
    Implied,
    Number(i16),
    Name,
}

/// One stored value. `name` is empty when the meaning is not known.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AecField {
    pub name: String,
    pub value: AecValue,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AecValue {
    /// Version number of a class level.
    Version(i16),
    Bit(bool),
    Byte(u8),
    Short(i16),
    Long(i32),
    Real(f64),
    Point(Vector3),
    Pair(Vector2),
    Text(String),
    /// A reference and its kind (2 soft owner, 3 hard owner, 4 soft pointer,
    /// 5 hard pointer).
    Reference(Handle, u8),
    /// Colour index, colour value and name flags as stored, then the names
    /// the flags announce. Drawings before AC1018 store the index only.
    Color(i16, i32, u8, Vec<String>),
    /// An optional owned object.
    Optional(Option<Box<AecRecord>>),
    /// An owned object that is always there.
    Object(Box<AecRecord>),
}

impl AecRecord {
    /// The value of the named field; the first one when it repeats.
    pub fn get(&self, name: &str) -> Option<&AecValue> {
        self.fields.iter().find(|field| field.name == name).map(|field| &field.value)
    }

    /// Every value of a named field, in stored order.
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a AecValue> + 'a {
        self.fields.iter().filter(move |field| field.name == name).map(|field| &field.value)
    }

    /// Replaces the value of a named field that holds the same kind of value.
    pub fn set(&mut self, name: &str, value: AecValue) -> bool {
        let Some(field) = self.fields.iter_mut().find(|field| field.name == name) else {
            return false;
        };
        let same = std::mem::discriminant(&field.value) == std::mem::discriminant(&value);
        if same {
            field.value = value;
        }
        same
    }

    pub fn real(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            AecValue::Real(value) => Some(*value),
            _ => None,
        }
    }

    pub fn integer(&self, name: &str) -> Option<i32> {
        match self.get(name)? {
            AecValue::Bit(value) => Some(i32::from(*value)),
            AecValue::Byte(value) => Some(i32::from(*value)),
            AecValue::Short(value) => Some(i32::from(*value)),
            AecValue::Long(value) => Some(*value),
            _ => None,
        }
    }

    pub fn point(&self, name: &str) -> Option<Vector3> {
        match self.get(name)? {
            AecValue::Point(value) => Some(*value),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            AecValue::Text(value) => Some(value),
            _ => None,
        }
    }

    /// A stored reference; `None` when it is null.
    pub fn reference(&self, name: &str) -> Option<Handle> {
        match self.get(name)? {
            AecValue::Reference(value, _) if !value.is_null() => Some(*value),
            _ => None,
        }
    }

    /// The owned object in a named field.
    pub fn object(&self, name: &str) -> Option<&AecRecord> {
        self.get(name)?.as_object()
    }

    /// The members of an owned array in a named field.
    pub fn items<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a AecRecord> + 'a {
        self.object(name).into_iter().flat_map(|array| array.all("item")).filter_map(AecValue::as_object)
    }

    /// The class-specific part of a drawing record: the object that a class
    /// body opens with, before its extension.
    pub fn body(&self) -> Option<&AecRecord> {
        self.fields.iter().find_map(|field| field.value.as_object())
    }

    /// [`Self::body`] for editing.
    pub fn body_mut(&mut self) -> Option<&mut AecRecord> {
        self.fields.iter_mut().find_map(|field| match &mut field.value {
            AecValue::Object(object) => Some(&mut **object),
            AecValue::Optional(object) => object.as_deref_mut(),
            _ => None,
        })
    }
}

impl AecValue {
    pub fn as_object(&self) -> Option<&AecRecord> {
        match self {
            AecValue::Object(object) => Some(object),
            AecValue::Optional(object) => object.as_deref(),
            _ => None,
        }
    }
}

impl ToolsetEntity {
    /// Every value of the class body. See the [module](self) description.
    pub fn native_record(&self) -> Result<AecRecord, DxfError> {
        read_record(&mut open_entity(self)?, &self.cpp_class_name)
    }

    /// [`Self::native_record`] of a record in a drawing of the given code
    /// page (`header.code_page`), which texts before AC1021 are stored in.
    pub fn native_record_in(&self, code_page: &str) -> Result<AecRecord, DxfError> {
        read_record(&mut open_entity_encoded(self, encoding(code_page))?, &self.cpp_class_name)
    }
}

impl ToolsetObject {
    /// Every value of the class body. See the [module](self) description.
    pub fn native_record(&self) -> Result<AecRecord, DxfError> {
        read_record(&mut open_object(self)?, &self.cpp_class_name)
    }

    /// [`Self::native_record`] of a record in a drawing of the given code
    /// page (`header.code_page`), which texts before AC1021 are stored in.
    pub fn native_record_in(&self, code_page: &str) -> Result<AecRecord, DxfError> {
        read_record(&mut open_object_encoded(self, encoding(code_page))?, &self.cpp_class_name)
    }
}

/// Writes `record` as the class body of the entity or object `handle`.
/// [`set_native_records`] for one record.
pub fn set_native_record(
    document: &mut CadDocument,
    handle: Handle,
    record: &AecRecord,
) -> Result<(), DxfError> {
    set_native_records(document, &[(handle, record.clone())])
}

/// Writes each record as the class body of the entity or object it is given
/// with: all of them, or none when one cannot be written.
///
/// The common data of the records (owner, layer, extended data, cached
/// graphics) is kept. A record cannot be written when its values do not
/// follow the layout of the class. One that is stored in another version than
/// the document's is stored in the document's from then on; its values have to
/// be read with [`ToolsetEntity::native_record_in`] or
/// [`ToolsetObject::native_record_in`], and texts and colours that the version
/// cannot hold take the nearest form it has.
pub fn set_native_records(
    document: &mut CadDocument,
    records: &[(Handle, AecRecord)],
) -> Result<(), DxfError> {
    // The writer indexes the whole drawing, so all records share one.
    let mut writer = DwgObjectWriter::new(document)?;
    let edits = records
        .iter()
        .map(|(handle, record)| edited(&mut writer, document, *handle, record.clone()))
        .collect::<Result<Vec<_>, _>>()?;
    drop(writer);
    store(document, edits);
    Ok(())
}

/// Stores every toolset record that was saved in another DWG version in the
/// version of the document. Returns how many of them had to stay as they are;
/// the writer refuses those.
///
/// The records keep the class versions they have: what changes is how a DWG of
/// the version holds texts, colours and references. A record that the layouts
/// do not cover is taken over whole where those are stored alike. Civil
/// records stay: their layouts depend on the version of the drawing.
pub fn convert_native_records(document: &mut CadDocument) -> Result<usize, DxfError> {
    let version = document.version;
    let other = |toolset: Toolset, stored: Option<DxfVersion>| {
        toolset != Toolset::Civil && stored.is_some_and(|stored| stored != version)
    };
    let code_page = &document.header.code_page;
    let mut writer = DwgObjectWriter::new(document)?;
    let mut left = 0;
    let mut edits = Vec::new();
    for entity in document.entities() {
        let EntityType::Extended(entity) = entity else { continue };
        let Some((_, data)) = entity.data.toolset_record().filter(|(toolset, data)| other(*toolset, data.dwg_source_version))
        else {
            continue;
        };
        let handle = entity.common.handle;
        let known = data.native_record_in(code_page).and_then(|record| edited(&mut writer, document, handle, record));
        let carried = |_| {
            let body = writer.carried_entity_body(data).ok_or_else(|| invalid("no layout"))?;
            let (raw, bits) = writer.replace_entity_body(&entity.common, data, body)?;
            Ok::<_, DxfError>((handle, Edited::Entity(Box::new(with_entity_body(data, version, raw, bits)))))
        };
        match known.or_else(carried) {
            Ok(edit) => edits.push(edit),
            Err(_) => left += 1,
        }
    }
    #[expect(clippy::iter_over_hash_type, reason = "each object is stored on its own")]
    for (&handle, object) in &document.objects {
        let Some((_, data)) = object.toolset_record().filter(|(toolset, data)| other(*toolset, data.raw_dwg_version))
        else {
            continue;
        };
        let known = data.native_record_in(code_page).and_then(|record| edited(&mut writer, document, handle, record));
        let carried = |_| {
            let body = writer.carried_object_body(data).ok_or_else(|| invalid("no layout"))?;
            let (raw, bits) = writer.replace_object_body(data, body)?;
            Ok::<_, DxfError>((handle, Edited::Object(Box::new(with_object_body(data, version, raw, bits)))))
        };
        match known.or_else(carried) {
            Ok(edit) => edits.push(edit),
            Err(_) => left += 1,
        }
    }
    drop(writer);
    store(document, edits);
    Ok(left)
}

/// `data` with the record bytes `raw` of `version`.
fn with_entity_body(data: &ToolsetEntity, version: DxfVersion, raw: Vec<u8>, bits: i64) -> ToolsetEntity {
    let mut edited = data.clone();
    edited.raw_dwg_data = Some(raw);
    // Before AC1024 the record does not say where its references start.
    if version >= DxfVersion::AC1024 {
        edited.dwg_handle_bits = bits;
    }
    edited.dwg_source_version = Some(version);
    edited
}

/// As [`with_entity_body`], of an object.
fn with_object_body(data: &ToolsetObject, version: DxfVersion, raw: Vec<u8>, bits: i64) -> ToolsetObject {
    let mut edited = data.clone();
    edited.raw_dwg_data = Some(raw);
    if version >= DxfVersion::AC1024 {
        edited.raw_dwg_handle_bits = bits;
    }
    edited.raw_dwg_version = Some(version);
    edited
}

enum Edited {
    Entity(Box<ToolsetEntity>),
    Object(Box<ToolsetObject>),
}

/// The entity or object `handle` with `record` as its class body.
fn edited(
    writer: &mut DwgObjectWriter<'_>,
    document: &CadDocument,
    handle: Handle,
    mut record: AecRecord,
) -> Result<(Handle, Edited), DxfError> {
    let version = document.version;
    let differs = || invalid("the written record does not read back the same");
    // The bytes of texts that stay in their version are kept, whatever the
    // code page makes of them.
    let encoding_of = |stored: Option<DxfVersion>| {
        let same = stored == Some(version);
        encoding(if same { "ANSI_1252" } else { &document.header.code_page })
    };
    if let Some(EntityType::Extended(entity)) = document.get_entity(handle) {
        let Some((_, data)) = entity.data.toolset_record() else {
            return Err(invalid("the entity is not a toolset record"));
        };
        let encoding = encoding_of(data.dwg_source_version);
        convert_colors(&mut record, data.dwg_source_version, version);
        let body = checked_body(&record, &data.cpp_class_name, version, encoding)?;
        let (raw, bits) = writer.replace_entity_body(&entity.common, data, body)?;
        #[cfg(feature = "arch")]
        let mut edited = with_entity_body(data, version, raw, bits);
        #[cfg(not(feature = "arch"))]
        let edited = with_entity_body(data, version, raw, bits);
        if read_record(&mut open_entity_encoded(&edited, encoding)?, &edited.cpp_class_name)? != record {
            return Err(differs());
        }
        #[cfg(feature = "arch")]
        edited.decode_fields();
        Ok((handle, Edited::Entity(Box::new(edited))))
    } else if let Some((_, data)) = document.objects.get(&handle).and_then(|object| object.toolset_record()) {
        let encoding = encoding_of(data.raw_dwg_version);
        convert_colors(&mut record, data.raw_dwg_version, version);
        let body = checked_body(&record, &data.cpp_class_name, version, encoding)?;
        let (raw, bits) = writer.replace_object_body(data, body)?;
        let edited = with_object_body(data, version, raw, bits);
        if read_record(&mut open_object_encoded(&edited, encoding)?, &edited.cpp_class_name)? != record {
            return Err(differs());
        }
        Ok((handle, Edited::Object(Box::new(edited))))
    } else {
        Err(invalid("no toolset record has this handle"))
    }
}

fn store(document: &mut CadDocument, edits: Vec<(Handle, Edited)>) {
    for (handle, edited) in edits {
        match edited {
            Edited::Entity(edited) => {
                if let Some(EntityType::Extended(entity)) = document.get_entity_mut(handle) {
                    if let Some((_, data)) = entity.data.toolset_record_mut() {
                        *data = *edited;
                    }
                }
            }
            Edited::Object(edited) => {
                if let Some((_, data)) = document.objects.get_mut(&handle).and_then(|object| object.toolset_record_mut()) {
                    *data = *edited;
                }
            }
        }
    }
}

fn encoding(code_page: &str) -> LegacyEncoding {
    encoding_from_dwg_code_page(dwg_code_page_index(code_page))
}

/// Gives the colours of a record stored in the version `stored` the form they
/// have in `version`: before AC1018 a colour is its index alone.
fn convert_colors(record: &mut AecRecord, stored: Option<DxfVersion>, version: DxfVersion) {
    let index_only = |version| version < DxfVersion::AC1018;
    let Some(stored) = stored.filter(|stored| index_only(*stored) != index_only(version)) else {
        return;
    };
    for field in &mut record.fields {
        match &mut field.value {
            AecValue::Object(object) | AecValue::Optional(Some(object)) => {
                convert_colors(object, Some(stored), version);
            }
            AecValue::Color(index, value, flags, names) => {
                let [kind, r, g, b] = value.to_be_bytes();
                if index_only(version) {
                    if kind == 0xC2 {
                        *index = Color::from_rgb(r, g, b).approximate_index();
                    }
                    (*value, *flags) = (0, 0);
                    names.clear();
                } else {
                    *value = match *index {
                        0 => i32::from_be_bytes([0xC1, 0, 0, 0]),
                        256 => i32::from_be_bytes([0xC0, 0, 0, 0]),
                        own => i32::from_be_bytes([0xC3, 0, 0, 0]) | i32::from(own),
                    };
                }
            }
            _ => {}
        }
    }
}

/// An object to add: the DXF name of its class, its owner and its class body.
pub struct NewObject {
    pub dxf_name: &'static str,
    /// The owner. The caller lists the object there: a dictionary is the only
    /// reactor of the objects it lists, other owners are none.
    pub owner: Handle,
    pub record: AecRecord,
}

const BASE_APPLICATION: &str = "AecBase80|Product Desc: Autodesk Architectural Desktop 2007 |Company: Autodesk,Inc. |WEB Address: www.autodesk.com";

/// The name that a class of `toolset` gives for its application.
fn application(toolset: Option<Toolset>, cpp: &str) -> String {
    let name = match toolset {
        _ if cpp.starts_with("AecDbMass") => "AecBaseEx80",
        Some(Toolset::Arch) => "AecArchBase80",
        _ => "AecBase80",
    };
    BASE_APPLICATION.replacen("AecBase80", name, 1)
}

/// The class number of an object class, registered as its own application
/// does when the drawing does not know the class yet.
fn register_base_class(document: &mut CadDocument, name: &str, cpp: &str, entity: bool) -> Result<i16, DxfError> {
    if !document.classes.contains(name) {
        let mut class = if entity { DxfClass::new_entity(name, cpp) } else { DxfClass::new(name, cpp) };
        class.application_name = application(crate::classes::toolset_of(name, cpp, ""), cpp);
        class.proxy_flags = ProxyFlags(if entity { 893 } else { 129 });
        class.dwg_version = 23;
        class.maintenance_version = 3;
        document.classes.add_or_update(class);
    }
    document
        .classes
        .get_by_name(name)
        .map(|class| class.class_number)
        .ok_or_else(|| invalid("AEC class was not registered"))
}

/// Adds objects of AEC classes and returns their handles: all of
/// them, or none when one does not follow the layout of its class.
///
/// For drawings from AC1024 on.
pub fn add_native_objects(document: &mut CadDocument, new: &[NewObject]) -> Result<Vec<Handle>, DxfError> {
    let version = document.version;
    if version < DxfVersion::AC1024 {
        return Err(invalid("an object of this class needs a drawing of version AC1024 or later"));
    }
    let mut places = Vec::with_capacity(new.len());
    for object in new {
        let type_code = register_base_class(document, object.dxf_name, &object.record.class_name, false)?;
        places.push((type_code, document.allocate_handle()));
    }
    let text = encoding(&document.header.code_page);
    // The writer indexes the whole drawing, so all objects share one.
    let mut writer = DwgObjectWriter::new(document)?;
    let mut added = Vec::with_capacity(new.len());
    for (NewObject { dxf_name, owner, record }, (type_code, handle)) in new.iter().zip(places) {
        let mut object = ToolsetObject::new(*dxf_name, handle, *owner);
        object.cpp_class_name = record.class_name.clone();
        if matches!(document.objects.get(owner), Some(ObjectType::Dictionary(_))) {
            object.reactors.push(*owner);
        }
        let body = encode(record, version, text)?;
        let (raw, bits) = writer.new_aec_object(type_code, handle, *owner, &object.reactors, body);
        object.raw_dwg_data = Some(raw);
        object.raw_dwg_handle_bits = bits;
        object.raw_dwg_version = Some(version);
        if object.native_record()? != *record {
            return Err(invalid("the written record does not read back the same"));
        }
        added.push(object);
    }
    drop(writer);
    let handles = added.iter().map(|object| object.handle).collect();
    let wrapped = added.into_iter().map(|object| {
        let handle = object.handle;
        let app = document
            .classes
            .get_by_name(&object.dxf_name)
            .map(|c| c.application_name.as_str())
            .unwrap_or("");
        let toolset = crate::classes::toolset_of(&object.dxf_name, &object.cpp_class_name, app)
            .unwrap_or(Toolset::Aec);
        let wrapped = ObjectType::from_toolset(toolset, object).unwrap_or_else(ObjectType::Aec);
        (handle, wrapped)
    });
    document.objects.extend(wrapped);
    Ok(handles)
}

/// Adds entities of AEC classes, each with its DXF name and class body, and
/// returns their handles: all of them, or none when one does not follow the
/// layout of its class. One without a handle gets one; one without an owner
/// goes into model space.
///
/// For drawings from AC1024 on.
pub fn add_native_entities(
    document: &mut CadDocument,
    new: Vec<(&'static str, EntityCommon, AecRecord)>,
) -> Result<Vec<Handle>, DxfError> {
    let version = document.version;
    if version < DxfVersion::AC1024 {
        return Err(invalid("an entity of this class needs a drawing of version AC1024 or later"));
    }
    let mut placed = Vec::with_capacity(new.len());
    for (dxf_name, mut common, record) in new {
        let type_code = register_base_class(document, dxf_name, &record.class_name, true)?;
        if common.handle.is_null() {
            common.handle = document.allocate_handle();
        }
        if common.owner_handle.is_null() {
            common.owner_handle = document.header.model_space_block_handle;
        }
        placed.push((type_code, dxf_name, common, record));
    }
    let text = encoding(&document.header.code_page);
    let mut writer = DwgObjectWriter::new(document)?;
    let mut added = Vec::with_capacity(placed.len());
    for (type_code, dxf_name, common, record) in placed {
        let (raw, bits) = writer.new_aec_entity(type_code, &common, encode(&record, version, text)?);
        let mut data = ToolsetEntity::from_parts(dxf_name, record.class_name.clone(), None);
        data.dwg_type_code = type_code;
        data = with_entity_body(&data, version, raw, bits);
        if data.native_record()? != record {
            return Err(invalid("the written record does not read back the same"));
        }
        #[cfg(feature = "arch")]
        data.decode_fields();
        let toolset = crate::classes::toolset_of(dxf_name, &record.class_name, "").unwrap_or(Toolset::Aec);
        let data = ExtendedEntityData::from_toolset(toolset, data).unwrap_or_else(ExtendedEntityData::Aec);
        added.push(EntityType::Extended(Box::new(ExtendedEntity { common, data })));
    }
    drop(writer);
    added.into_iter().map(|entity| document.add_entity(entity)).collect()
}

fn checked_body(
    record: &AecRecord,
    class_name: &str,
    version: DxfVersion,
    encoding: LegacyEncoding,
) -> Result<NewClassBody, DxfError> {
    if record.class_name != class_name {
        return Err(invalid(format!("a {class_name} record cannot hold {}", record.class_name)));
    }
    encode(record, version, encoding)
}

/// The class body of `record` in the streams of a DWG version.
fn encode(record: &AecRecord, version: DxfVersion, encoding: LegacyEncoding) -> Result<NewClassBody, DxfError> {
    let dwg = crate::io::dwg::dwg_version::DwgVersion::from_dxf_version(version)?;
    let mut writer = DwgMergedWriter::with_encoding(dwg, version, encoding);
    let mut references = Vec::new();
    write_record(&mut writer, &mut references, record)?;
    let stream = |bits: &DwgBitWriter| {
        ProxyPayload::from_bits(&bits.to_bytes_snapshot(), bits.position_in_bits() as u32)
    };
    Ok(NewClassBody { payload: stream(writer.main()), text: stream(writer.text()), references })
}

fn invalid(message: impl Into<String>) -> DxfError {
    DxfError::Parse(message.into())
}

// ---------------------------------------------------------------------------
// Layout table
// ---------------------------------------------------------------------------

struct Level {
    base: Option<&'static str>,
    steps: Vec<Step>,
}

enum Step {
    Field(&'static str, Kind),
    Repeat(&'static str, Vec<Step>),
    When(Test, Vec<Step>, Vec<Step>),
    Uncovered,
}

#[derive(Clone, Copy)]
enum Kind {
    Version,
    Bit,
    Byte,
    Short,
    Long,
    Real,
    Point,
    Pair,
    Text,
    Reference,
    Color,
    Any,
    Optional(&'static str),
    Object(&'static str),
}

enum Test {
    All(Vec<Test>),
    One(Vec<Test>),
    Compare { name: &'static str, mask: i32, sign: &'static str, value: i32 },
}

struct Layouts {
    levels: BTreeMap<&'static str, Level>,
    numbers: HashMap<i16, &'static str>,
}

static LAYOUTS: LazyLock<Layouts> = LazyLock::new(|| {
    let mut layouts = Layouts { levels: BTreeMap::new(), numbers: HashMap::new() };
    for line in include_str!("records.txt").lines() {
        let Some((head, fields)) = line.split_once(" = ") else { continue };
        let (names, base) = match head.split_once(" < ") {
            Some((names, base)) => (names, Some(base)),
            None => (head, None),
        };
        let mut names = names.split(' ');
        let Some(class) = names.next() else { continue };
        for number in names.filter_map(|number| number.parse().ok()) {
            layouts.numbers.insert(number, class);
        }
        let steps = steps(&mut fields.split(' ').peekable());
        layouts.levels.insert(class, Level { base, steps });
    }
    layouts
});

type Words = std::iter::Peekable<std::str::Split<'static, char>>;

fn steps(words: &mut Words) -> Vec<Step> {
    let mut list = Vec::new();
    while let Some(word) = words.peek().copied() {
        if word == "]" || word.starts_with('}') {
            break;
        }
        words.next();
        if let Some(count) = word.strip_prefix('[') {
            list.push(Step::Repeat(count, steps(words)));
            words.next();
        } else if let Some(test) = word.strip_prefix('?') {
            let test = Test::parse(test.trim_end_matches('{'));
            let met = steps(words);
            let other = if words.next() == Some("}{") {
                let other = steps(words);
                words.next();
                other
            } else {
                Vec::new()
            };
            list.push(Step::When(test, met, other));
        } else {
            let (name, kind) = word.split_once(':').unwrap_or(("", word));
            list.push(match kind {
                "v" => Step::Field("v", Kind::Version),
                "B" => Step::Field(name, Kind::Bit),
                "C" => Step::Field(name, Kind::Byte),
                "S" => Step::Field(name, Kind::Short),
                "L" => Step::Field(name, Kind::Long),
                "D" => Step::Field(name, Kind::Real),
                "P" => Step::Field(name, Kind::Point),
                "Q" => Step::Field(name, Kind::Pair),
                "T" => Step::Field(name, Kind::Text),
                "H" => Step::Field(name, Kind::Reference),
                "K" => Step::Field(name, Kind::Color),
                "*" => Step::Field(name, Kind::Any),
                other => match (other.strip_prefix('*'), other.strip_prefix('&')) {
                    (Some(class), _) => Step::Field(name, Kind::Optional(class)),
                    (_, Some(class)) => Step::Field(name, Kind::Object(class)),
                    _ => Step::Uncovered,
                },
            });
        }
    }
    list
}

impl Test {
    fn parse(text: &'static str) -> Test {
        /// Joins the tests between one separator into one.
        type Join = fn(Vec<Test>) -> Test;
        let joins: [(char, Join); 2] = [('|', Test::One), (',', Test::All)];
        for (separator, join) in joins {
            let mut depth = 0;
            let parts: Vec<&'static str> = text
                .split(|c| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    c == separator && depth == 0
                })
                .collect();
            if parts.len() > 1 {
                return join(parts.into_iter().map(Test::parse).collect());
            }
        }
        if let Some(inner) = text.strip_prefix('(').and_then(|text| text.strip_suffix(')')) {
            return Test::parse(inner);
        }
        for sign in [">=", "<=", "!=", "<", ">", "="] {
            if let Some((left, right)) = text.split_once(sign) {
                let (name, mask) = left.split_once('&').unwrap_or((left, "-1"));
                if let (Ok(mask), Ok(value)) = (mask.parse(), right.parse()) {
                    return Test::Compare { name, mask, sign, value };
                }
            }
        }
        Test::One(Vec::new())
    }

    fn met(&self, scope: &Scope<'_>, last_version: i16) -> bool {
        match self {
            Test::All(tests) => tests.iter().all(|test| test.met(scope, last_version)),
            Test::One(tests) => tests.iter().any(|test| test.met(scope, last_version)),
            Test::Compare { name, mask, sign, value } => {
                let left = match *name {
                    "V" => i32::from(last_version),
                    "L" => i32::from(scope.number),
                    field => scope.value(field),
                } & mask;
                match *sign {
                    ">=" => left >= *value,
                    "<=" => left <= *value,
                    "!=" => left != *value,
                    "<" => left < *value,
                    ">" => left > *value,
                    _ => left == *value,
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// The numbers a layout refers to by name, while one object is read.
struct Scope<'a> {
    number: i16,
    values: HashMap<&'a str, i32>,
}

impl<'a> Scope<'a> {
    fn value(&self, name: &str) -> i32 {
        self.values.get(name).copied().unwrap_or(0)
    }

    /// Keeps the number that the layout calls `name`.
    fn note(&mut self, name: &'a str, value: &AecValue) {
        let number = match value {
            AecValue::Version(value) | AecValue::Short(value) => i32::from(*value),
            AecValue::Bit(value) => i32::from(*value),
            AecValue::Byte(value) => i32::from(*value),
            AecValue::Long(value) => *value,
            AecValue::Reference(handle, _) => i32::from(!handle.is_null()),
            _ => return,
        };
        if !name.is_empty() {
            self.values.insert(name, number);
        }
    }
}

impl AecField {
    /// One-letter names only serve the layout itself.
    fn stored(name: &str, value: AecValue) -> Self {
        let name = if name.len() > 1 { name.to_string() } else { String::new() };
        Self { name, value }
    }
}

/// Deepest nesting followed. Real records stay far below it.
const MAX_DEPTH: usize = 64;

struct Reading<'a> {
    reader: &'a mut DwgMergedReader,
    last_version: i16,
    depth: usize,
}

fn read_record(reader: &mut DwgMergedReader, class_name: &str) -> Result<AecRecord, DxfError> {
    let mut reading = Reading { reader, last_version: 0, depth: 0 };
    let record = reading.object(class_name, 0, AecClassTag::Implied)?;
    let reader = reading.reader;
    reader.check_error()?;
    let left = (
        reader.main_remaining_bits(),
        reader.text_remaining_bits(),
        reader.handle_remaining_bits(),
    );
    if left.0 != 0 || left.1 != 0 || left.2 >= 8 {
        return Err(invalid(format!("{class_name}: the layout leaves {left:?} bits unread")));
    }
    Ok(record)
}

impl Reading<'_> {
    fn object(
        &mut self,
        class: &str,
        number: i16,
        class_tag: AecClassTag,
    ) -> Result<AecRecord, DxfError> {
        if self.depth >= MAX_DEPTH {
            return Err(invalid(format!("{class}: nested too deeply")));
        }
        self.depth += 1;
        let mut scope = Scope { number, values: HashMap::new() };
        let mut fields = Vec::new();
        self.level(class, &mut scope, &mut fields)?;
        self.depth -= 1;
        Ok(AecRecord { class_name: class.to_string(), class_tag, fields })
    }

    fn level(
        &mut self,
        class: &str,
        scope: &mut Scope<'static>,
        fields: &mut Vec<AecField>,
    ) -> Result<(), DxfError> {
        let level =
            LAYOUTS.levels.get(class).ok_or_else(|| invalid(format!("no layout for class {class}")))?;
        if let Some(base) = level.base {
            self.level(base, scope, fields)?;
        }
        self.steps(&level.steps, scope, fields)
    }

    fn steps(
        &mut self,
        steps: &'static [Step],
        scope: &mut Scope<'static>,
        fields: &mut Vec<AecField>,
    ) -> Result<(), DxfError> {
        for step in steps {
            match step {
                Step::Field(name, kind) => {
                    let value = self.value(*kind)?;
                    self.reader.check_error()?;
                    scope.note(name, &value);
                    fields.push(AecField::stored(name, value));
                }
                Step::Repeat(count, steps) => {
                    for _ in 0..scope.value(count) {
                        self.steps(steps, scope, fields)?;
                    }
                }
                Step::When(test, met, other) => {
                    let steps = if test.met(scope, self.last_version) { met } else { other };
                    self.steps(steps, scope, fields)?;
                }
                Step::Uncovered => return Err(invalid("the layouts do not cover this form")),
            }
        }
        Ok(())
    }

    fn text(&mut self) -> Result<String, DxfError> {
        if self.reader.dxf_version() >= DxfVersion::AC1021 && self.reader.text_remaining_bits() <= 0 {
            return Err(invalid("the record holds fewer texts than its layout"));
        }
        Ok(self.reader.read_variable_text())
    }

    fn value(&mut self, kind: Kind) -> Result<AecValue, DxfError> {
        // A read past the end only flags the reader, so a long repeat over a
        // short record has to stop here.
        if self.reader.main_remaining_bits() <= 0 && !matches!(kind, Kind::Text | Kind::Reference) {
            return Err(invalid("the record is shorter than its layout"));
        }
        let reader = &mut *self.reader;
        Ok(match kind {
            Kind::Version => {
                let version = reader.read_bit_short();
                if !(1..=80).contains(&version) {
                    return Err(invalid(format!("{version} is not a class version")));
                }
                self.last_version = version;
                AecValue::Version(version)
            }
            Kind::Bit => AecValue::Bit(reader.read_bit()),
            Kind::Byte => AecValue::Byte(reader.read_byte()),
            Kind::Short => AecValue::Short(reader.read_bit_short()),
            Kind::Long => AecValue::Long(reader.read_bit_long()),
            Kind::Real => AecValue::Real(reader.read_bit_double()),
            Kind::Point => AecValue::Point(reader.read_3bit_double()),
            Kind::Pair => AecValue::Pair(reader.read_2raw_double()),
            Kind::Text => AecValue::Text(self.text()?),
            Kind::Reference => {
                if reader.handle_remaining_bits() < 8 {
                    return Err(invalid("the record holds fewer references than its layout"));
                }
                let (handle, kind) = reader.read_typed_handle();
                AecValue::Reference(Handle::new(handle), kind.code())
            }
            Kind::Color => {
                let index = reader.read_bit_short();
                if reader.dxf_version() < DxfVersion::AC1018 {
                    return Ok(AecValue::Color(index, 0, 0, Vec::new()));
                }
                let value = reader.read_bit_long();
                let flags = reader.read_byte();
                let names = (0..(flags & 3).count_ones()).map(|_| self.text()).collect::<Result<_, _>>()?;
                AecValue::Color(index, value, flags, names)
            }
            Kind::Any => {
                if !reader.read_bit() {
                    return Ok(AecValue::Optional(None));
                }
                let object = if reader.read_bit() {
                    let number = reader.read_bit_short();
                    let class = LAYOUTS
                        .numbers
                        .get(&number)
                        .ok_or_else(|| invalid(format!("no layout for class number {number}")))?;
                    self.object(class, number, AecClassTag::Number(number))?
                } else {
                    let class = self.text()?;
                    self.object(&class, 0, AecClassTag::Name)?
                };
                AecValue::Optional(Some(Box::new(object)))
            }
            Kind::Optional(class) => AecValue::Optional(if reader.read_bit() {
                Some(Box::new(self.object(class, 0, AecClassTag::Implied)?))
            } else {
                None
            }),
            Kind::Object(class) => {
                AecValue::Object(Box::new(self.object(class, 0, AecClassTag::Implied)?))
            }
        })
    }
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

fn write_record(
    writer: &mut DwgMergedWriter,
    references: &mut Vec<ProxyObjectReference>,
    record: &AecRecord,
) -> Result<(), DxfError> {
    for field in &record.fields {
        match &field.value {
            AecValue::Version(value) | AecValue::Short(value) => writer.write_bit_short(*value),
            AecValue::Bit(value) => writer.write_bit(*value),
            AecValue::Byte(value) => writer.write_byte(*value),
            AecValue::Long(value) => writer.write_bit_long(*value),
            AecValue::Real(value) => writer.write_bit_double(*value),
            AecValue::Point(value) => writer.write_3bit_double(*value),
            AecValue::Pair(value) => writer.write_2raw_double(*value),
            AecValue::Text(value) => writer.write_variable_text(value),
            AecValue::Reference(handle, kind) => {
                let kind = match kind {
                    0 => ProxyReferenceKind::Undefined,
                    2 => ProxyReferenceKind::SoftOwnership,
                    3 => ProxyReferenceKind::HardOwnership,
                    4 => ProxyReferenceKind::SoftPointer,
                    5 => ProxyReferenceKind::HardPointer,
                    other => return Err(invalid(format!("{other} is not a reference kind"))),
                };
                references.push(ProxyObjectReference { handle: *handle, kind });
            }
            AecValue::Color(index, value, flags, names) => {
                writer.write_bit_short(*index);
                if writer.dxf_version() >= DxfVersion::AC1018 {
                    writer.write_bit_long(*value);
                    writer.write_byte(*flags);
                    for name in names {
                        writer.write_variable_text(name);
                    }
                }
            }
            AecValue::Object(object) => write_record(writer, references, object)?,
            AecValue::Optional(None) => writer.write_bit(false),
            AecValue::Optional(Some(object)) => {
                writer.write_bit(true);
                match object.class_tag {
                    AecClassTag::Implied => {}
                    AecClassTag::Number(number) => {
                        writer.write_bit(true);
                        writer.write_bit_short(number);
                    }
                    AecClassTag::Name => {
                        writer.write_bit(false);
                        writer.write_variable_text(&object.class_name);
                    }
                }
                write_record(writer, references, object)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_word_is_known() {
        fn check(steps: &[Step], class: &str) {
            for step in steps {
                match step {
                    Step::Field(_, Kind::Optional(owned) | Kind::Object(owned)) => {
                        assert!(LAYOUTS.levels.contains_key(owned), "{class} owns {owned}");
                    }
                    Step::Field(..) | Step::Uncovered => {}
                    Step::Repeat(_, steps) => check(steps, class),
                    Step::When(test, met, other) => {
                        assert!(!matches!(test, Test::One(tests) if tests.is_empty()), "{class}");
                        check(met, class);
                        check(other, class);
                    }
                }
            }
        }
        for (class, level) in &LAYOUTS.levels {
            check(&level.steps, class);
            assert!(level.base.is_none_or(|base| LAYOUTS.levels.contains_key(base)), "{class}");
        }
        assert_eq!(LAYOUTS.numbers.get(&558), Some(&"AecImpDoor"));
    }

    #[cfg(feature = "arch")]
    #[test]
    fn an_edited_wall_and_its_style_are_saved() {
        use crate::{DwgReader, DwgWriter};
        let mut document =
            super::super::arch::wall(Vector3::ZERO, Vector3::new(4000.0, 0.0, 0.0), 200.0, 3000.0, None).unwrap();
        let (handle, mut wall) = document
            .entities()
            .find_map(|entity| match entity {
                EntityType::Extended(entity) => {
                    let (_, data) = entity.data.toolset_record()?;
                    Some((entity.common.handle, data.native_record().unwrap()))
                }
                _ => None,
            })
            .unwrap();
        let body = wall.body_mut().unwrap();
        assert_eq!(body.real("width"), Some(200.0));
        assert_eq!(body.real("length"), Some(4000.0));
        let style = body.reference("style").unwrap();
        assert!(body.set("height", AecValue::Real(2750.5)));
        assert!(!body.set("height", AecValue::Long(1)));
        set_native_record(&mut document, handle, &wall).unwrap();

        let record = |document: &CadDocument| document.objects[&style].toolset_record().unwrap().1.native_record();
        let mut wall_style = record(&document).unwrap();
        assert!(wall_style.body_mut().unwrap().set("name", AecValue::Text("Partition".into())));
        set_native_record(&mut document, style, &wall_style).unwrap();

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let saved = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        assert_eq!(record(&saved).unwrap(), wall_style);
        let Some(EntityType::Extended(entity)) = saved.get_entity(handle) else { panic!("the wall is gone") };
        assert_eq!(entity.data.toolset_record().unwrap().1.native_record().unwrap(), wall);
    }
}
