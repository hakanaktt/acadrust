//! Complete reading and writing of the class bodies of toolset records.
//!
//! [`ToolsetEntity::native_record`] and [`ToolsetObject::native_record`] read
//! a class body into an [`AecRecord`]: every value of every class level, in
//! stored order. [`set_native_record`] writes an edited one back. A record is
//! returned only when its layout accounts for all of its bits, texts and
//! references; anything else is an error and the record stays as stored.
//!
//! The layouts are in the `records.txt` of each toolset family (the AEC
//! platform with Arch, MEP, Mechanical, Plant, Map), one class level per line:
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
//! | `@` | object whose class the next text names |
//! | `[n ...]` `[n+1 ...]` `[4 ...]` | repeated as often as the field `n` says, once more, four times; a negative `n` is none |
//! | `[~ ... ^test ...]` | repeated until the test holds, which ends the repetition at once |
//! | `?test{ ... }{ ... }` | depends on a test; the second part is optional |
//! | `$name=3` | gives a number a name, nothing is stored |
//! | `!` | a form the layouts do not cover |
//!
//! A field that something refers to, or whose meaning is known, has its name
//! before a colon. Names are known in the object they are in; one that starts
//! with `$` is known in the whole record from there on. In a test, `v` is the
//! version of the level, `V` the last version read, `L` the class number of the
//! object the level belongs to, `$class` the class of the record,
//! `$dwg_version` the number of the DWG version and `$project_build` a number
//! of the drawing ([`SchemaNumbers`]); `,` is "and", `|` is "or" and binds
//! weaker. Texts compare with `=` and `!=`.
//!
//! Identifiers and other raw data are repeated bytes. A handle among the data
//! bits is a byte with the number of bytes that follow, high byte first.
//!
//! The order and types of the fields come from a published description of these
//! classes and were checked against real records: a class is listed once records
//! of it were read to their last bit.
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

use super::toolset::{open_entity_encoded, open_object_encoded};
use super::{Toolset, ToolsetEntity, ToolsetObject};
use crate::entities::EntityType;
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
use crate::io::dwg::dwg_stream_writers::bit_writer::DwgBitWriter;
use crate::io::dwg::dwg_stream_writers::object_writer::native_aec::NewClassBody;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dxf::code_page::{dwg_code_page_index, encoding_from_dwg_code_page, LegacyEncoding};
use crate::objects::{ProxyObjectReference, ProxyPayload, ProxyReferenceKind};
use crate::types::{Color, DxfVersion, Handle, Vector2, Vector3};
use crate::CadDocument;

#[cfg(feature = "arch")]
pub(super) use text::{from_text, quoted};
#[cfg(all(feature = "arch", feature = "mechanical"))]
pub(super) use text::from_text_with;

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
    /// The class name is a text before the object.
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

    /// Every owned object in the fields of that name.
    pub fn objects<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a AecRecord> + 'a {
        self.all(name).filter_map(AecValue::as_object)
    }

    /// The references in the fields of that name, without null ones.
    pub fn references(&self, name: &str) -> Vec<Handle> {
        let reference = |value: &AecValue| match value {
            AecValue::Reference(handle, _) if !handle.is_null() => Some(*handle),
            _ => None,
        };
        self.all(name).filter_map(reference).collect()
    }

    /// The points in the fields of that name.
    pub fn points(&self, name: &str) -> Vec<Vector3> {
        let point = |value: &AecValue| match value {
            AecValue::Point(point) => Some(*point),
            _ => None,
        };
        self.all(name).filter_map(point).collect()
    }

    /// The real numbers in the fields of that name.
    pub fn reals(&self, name: &str) -> Vec<f64> {
        let real = |value: &AecValue| match value {
            AecValue::Real(value) => Some(*value),
            _ => None,
        };
        self.all(name).filter_map(real).collect()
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

impl AecRecord {
    /// Whether both hold the same values, numbers compared by their bits: some
    /// classes store memory that was never set, and a value that is not a
    /// number equals nothing, not even itself.
    pub fn same_bits(&self, other: &AecRecord) -> bool {
        self.class_name == other.class_name
            && self.class_tag == other.class_tag
            && self.fields.len() == other.fields.len()
            && self.fields.iter().zip(&other.fields).all(|(one, two)| one.name == two.name && one.value.same_bits(&two.value))
    }
}

impl AecValue {
    fn same_bits(&self, other: &AecValue) -> bool {
        let same = |one: f64, two: f64| one.to_bits() == two.to_bits();
        match (self, other) {
            (AecValue::Real(one), AecValue::Real(two)) => same(*one, *two),
            (AecValue::Point(one), AecValue::Point(two)) => {
                same(one.x, two.x) && same(one.y, two.y) && same(one.z, two.z)
            }
            (AecValue::Pair(one), AecValue::Pair(two)) => same(one.x, two.x) && same(one.y, two.y),
            (AecValue::Object(one), AecValue::Object(two))
            | (AecValue::Optional(Some(one)), AecValue::Optional(Some(two))) => one.same_bits(two),
            _ => self == other,
        }
    }

    pub fn as_object(&self) -> Option<&AecRecord> {
        match self {
            AecValue::Object(object) => Some(object),
            AecValue::Optional(object) => object.as_deref(),
            _ => None,
        }
    }
}

/// An origin with three axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub origin: Vector3,
    pub x_axis: Vector3,
    pub y_axis: Vector3,
    pub z_axis: Vector3,
}

impl Frame {
    /// The frame in the fields of a record.
    pub fn of(record: &AecRecord) -> Option<Self> {
        Some(Self {
            origin: record.point("origin")?,
            x_axis: record.point("x_axis")?,
            y_axis: record.point("y_axis")?,
            z_axis: record.point("z_axis")?,
        })
    }
}

/// Numbers of a drawing that the layouts of some records depend on.
///
/// [`Default`] is what a drawing without them is read with, and what
/// [`ToolsetEntity::native_record`] uses. Only Mechanical records need them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaNumbers {
    /// The build that the `ACAMPROJECT` record of the drawing states.
    pub project_build: i16,
}

impl Default for SchemaNumbers {
    fn default() -> Self {
        Self { project_build: 79 }
    }
}

impl SchemaNumbers {
    /// The numbers of a drawing. Looks through its objects, so keep the result
    /// to read many records.
    pub fn of(document: &CadDocument) -> Self {
        let build = document.objects.values().find_map(|object| {
            let (_, data) = object.toolset_record()?;
            if data.cpp_class_name != "AcAmProject" {
                return None;
            }
            let mut reader = open_object_encoded(data, encoding(UNCONVERTED)).ok()?;
            for _ in 0..3 {
                reader.read_byte();
            }
            let build = reader.read_bit_short();
            reader.check_error().ok().map(|()| build)
        });
        build.map_or_else(Self::default, |project_build| Self { project_build })
    }
}

/// The code page of texts that are read and written back as they are: every
/// byte has a character in it.
const UNCONVERTED: &str = "ANSI_1252";

impl ToolsetEntity {
    /// Every value of the class body. See the [module](self) description.
    pub fn native_record(&self) -> Result<AecRecord, DxfError> {
        self.native_record_with(&SchemaNumbers::default())
    }

    /// [`Self::native_record`] of a record in a drawing with the given numbers.
    pub fn native_record_with(&self, numbers: &SchemaNumbers) -> Result<AecRecord, DxfError> {
        self.record(UNCONVERTED, numbers)
    }

    /// [`Self::native_record`] of a record in a drawing of the given code
    /// page (`header.code_page`), which texts before AC1021 are stored in.
    pub fn native_record_in(&self, code_page: &str) -> Result<AecRecord, DxfError> {
        self.record(code_page, &SchemaNumbers::default())
    }

    fn record(&self, code_page: &str, numbers: &SchemaNumbers) -> Result<AecRecord, DxfError> {
        read_record(&mut open_entity_encoded(self, encoding(code_page))?, &self.cpp_class_name, numbers)
    }
}

impl ToolsetObject {
    /// Every value of the class body. See the [module](self) description.
    pub fn native_record(&self) -> Result<AecRecord, DxfError> {
        self.native_record_with(&SchemaNumbers::default())
    }

    /// [`Self::native_record`] of a record in a drawing with the given numbers.
    pub fn native_record_with(&self, numbers: &SchemaNumbers) -> Result<AecRecord, DxfError> {
        self.record(UNCONVERTED, numbers)
    }

    /// [`Self::native_record`] of a record in a drawing of the given code
    /// page (`header.code_page`), which texts before AC1021 are stored in.
    pub fn native_record_in(&self, code_page: &str) -> Result<AecRecord, DxfError> {
        self.record(code_page, &SchemaNumbers::default())
    }

    fn record(&self, code_page: &str, numbers: &SchemaNumbers) -> Result<AecRecord, DxfError> {
        read_record(&mut open_object_encoded(self, encoding(code_page))?, &self.cpp_class_name, numbers)
    }
}

impl CadDocument {
    /// Every value of the class body of the toolset entity or object `handle`,
    /// read as [`set_native_records`] writes it back. To read many records, use
    /// [`ToolsetEntity::native_record_with`] with one [`SchemaNumbers::of`].
    pub fn native_record(&self, handle: Handle) -> Result<AecRecord, DxfError> {
        let numbers = SchemaNumbers::of(self);
        let code_page = |stored: Option<DxfVersion>| {
            if stored == Some(self.version) { UNCONVERTED } else { self.header.code_page.as_str() }
        };
        if let Some(EntityType::Extended(entity)) = self.get_entity(handle) {
            if let Some((_, data)) = entity.data.toolset_record() {
                return data.record(code_page(data.dwg_source_version), &numbers);
            }
        }
        match self.objects.get(&handle).and_then(|object| object.toolset_record()) {
            Some((_, data)) => data.record(code_page(data.raw_dwg_version), &numbers),
            None => Err(invalid("no toolset record has this handle")),
        }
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
    let numbers = SchemaNumbers::of(document);
    let edits = records
        .iter()
        .map(|(handle, record)| edited(&mut writer, document, &numbers, *handle, record.clone()))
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
    let numbers = SchemaNumbers::of(document);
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
        let known = data.record(code_page, &numbers).and_then(|record| edited(&mut writer, document, &numbers, handle, record));
        let carried = |_| {
            if data.cpp_class_name == "AmdtNote" && has_columns(data.dwg_source_version) != has_columns(Some(version)) {
                return Err(invalid("the text of a note is stored another way"));
            }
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
        let known = data.record(code_page, &numbers).and_then(|record| edited(&mut writer, document, &numbers, handle, record));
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
pub(super) fn with_entity_body(data: &ToolsetEntity, version: DxfVersion, raw: Vec<u8>, bits: i64) -> ToolsetEntity {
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
    numbers: &SchemaNumbers,
    handle: Handle,
    mut record: AecRecord,
) -> Result<(Handle, Edited), DxfError> {
    let version = document.version;
    let differs = || invalid("the written record does not read back the same");
    // The bytes of texts that stay in their version are kept, whatever the
    // code page makes of them.
    let encoding_of = |stored: Option<DxfVersion>| {
        let same = stored == Some(version);
        encoding(if same { UNCONVERTED } else { &document.header.code_page })
    };
    if let Some(EntityType::Extended(entity)) = document.get_entity(handle) {
        let Some((_, data)) = entity.data.toolset_record() else {
            return Err(invalid("the entity is not a toolset record"));
        };
        let encoding = encoding_of(data.dwg_source_version);
        convert_colors(&mut record, data.dwg_source_version, version);
        convert_note_texts(&mut record, data.dwg_source_version, version);
        let body = checked_body(&record, &data.cpp_class_name, version, encoding)?;
        let (raw, bits) = writer.replace_entity_body(&entity.common, data, body)?;
        #[cfg(feature = "arch")]
        let mut edited = with_entity_body(data, version, raw, bits);
        #[cfg(not(feature = "arch"))]
        let edited = with_entity_body(data, version, raw, bits);
        if !read_record(&mut open_entity_encoded(&edited, encoding)?, &edited.cpp_class_name, numbers)?.same_bits(&record) {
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
        if !read_record(&mut open_object_encoded(&edited, encoding)?, &edited.cpp_class_name, numbers)?.same_bits(&record) {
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

pub(super) fn encoding(code_page: &str) -> LegacyEncoding {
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

/// Whether the multiline texts in a record say if they have columns.
fn has_columns(version: Option<DxfVersion>) -> bool {
    version.is_some_and(|version| version >= DxfVersion::AC1032)
}

/// Gives the multiline texts of a note the form they have in `version`. One
/// with columns or a text frame stays, and is refused where there are none.
fn convert_note_texts(record: &mut AecRecord, stored: Option<DxfVersion>, version: DxfVersion) {
    let wanted = has_columns(Some(version));
    if stored.is_none() || has_columns(stored) == wanted {
        return;
    }
    for field in &mut record.fields {
        if let AecValue::Object(object) | AecValue::Optional(Some(object)) = &mut field.value {
            convert_note_texts(object, stored, version);
        }
    }
    if record.class_name == "EmbeddedMText" {
        let none = AecValue::Bit(false);
        if wanted {
            record.fields.push(AecField { name: String::new(), value: none });
        } else if record.fields.last().is_some_and(|field| field.value == none) {
            record.fields.pop();
        }
    }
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
pub(super) fn encode(record: &AecRecord, version: DxfVersion, encoding: LegacyEncoding) -> Result<NewClassBody, DxfError> {
    let dwg = crate::io::dwg::dwg_version::DwgVersion::from_dxf_version(version)?;
    let mut writer = DwgMergedWriter::with_encoding(dwg, version, encoding);
    let mut references = Vec::new();
    write_record(&mut writer, &mut references, record)?;
    let stream = |bits: &DwgBitWriter| {
        ProxyPayload::from_bits(&bits.to_bytes_snapshot(), bits.position_in_bits() as u32)
    };
    Ok(NewClassBody { payload: stream(writer.main()), text: stream(writer.text()), references })
}

pub(super) fn invalid(message: impl Into<String>) -> DxfError {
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
    Repeat(Count, Vec<Step>),
    When(Test, Vec<Step>, Vec<Step>),
    /// Ends the repetition it is in.
    End(Test),
    Set(&'static str, i32),
    Uncovered,
}

enum Count {
    Fixed(i32),
    /// The number in a field, and what is added to it.
    Field(&'static str, i32),
    UntilEnd,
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
    Named,
    Optional(&'static str),
    Object(&'static str),
}

enum Test {
    All(Vec<Test>),
    One(Vec<Test>),
    Compare { name: &'static str, mask: i32, sign: &'static str, value: i32 },
    /// Whether a text is the given one.
    Text { name: &'static str, text: &'static str, is: bool },
}

struct Layouts {
    levels: BTreeMap<&'static str, Level>,
    numbers: HashMap<i16, &'static str>,
}

const TABLES: usize = cfg!(feature = "aec") as usize
    + cfg!(feature = "mechanical") as usize
    + cfg!(feature = "plant") as usize
    + cfg!(feature = "map") as usize;

/// The layouts of each toolset family. No class is in two of them.
static LAYOUTS: [LazyLock<Layouts>; TABLES] = [
    #[cfg(feature = "aec")]
    LazyLock::new(|| {
        Layouts::parse(&[
            include_str!("aec/records.txt"),
            #[cfg(feature = "mep")]
            include_str!("aec/mep/records.txt"),
        ])
    }),
    #[cfg(feature = "mechanical")]
    LazyLock::new(|| Layouts::parse(&[include_str!("mechanical/records.txt")])),
    #[cfg(feature = "plant")]
    LazyLock::new(|| Layouts::parse(&[include_str!("plant/records.txt")])),
    #[cfg(feature = "map")]
    LazyLock::new(|| Layouts::parse(&[include_str!("map3d/records.txt")])),
];

impl Layouts {
    /// The table of one family, which may be in several texts.
    fn parse(texts: &[&'static str]) -> Layouts {
        let mut layouts = Layouts { levels: BTreeMap::new(), numbers: HashMap::new() };
        for line in texts.iter().flat_map(|text| text.lines()) {
            let Some((head, fields)) = line.split_once(" =") else { continue };
            let (names, base) = match head.split_once(" < ") {
                Some((names, base)) => (names, Some(base)),
                None => (head, None),
            };
            let mut names = names.split(' ');
            let Some(class) = names.next() else { continue };
            for number in names.filter_map(|number| number.parse().ok()) {
                layouts.numbers.insert(number, class);
            }
            let fields = fields.trim();
            let steps = if fields.is_empty() { Vec::new() } else { steps(&mut fields.split(' ').peekable()) };
            layouts.levels.insert(class, Level { base, steps });
        }
        layouts
    }

    /// The table that has the class.
    fn of(class: &str) -> Result<&'static Layouts, DxfError> {
        LAYOUTS
            .iter()
            .map(|table| &**table)
            .find(|table| table.levels.contains_key(class))
            .ok_or_else(|| invalid(format!("no layout for class {class}")))
    }
}

impl Count {
    fn parse(text: &'static str) -> Count {
        if text == "~" {
            return Count::UntilEnd;
        }
        if let Ok(count) = text.parse() {
            return Count::Fixed(count);
        }
        let (name, added) = text.split_at(text.find(['+', '-']).unwrap_or(text.len()));
        Count::Field(name, added.parse().unwrap_or(0))
    }
}

type Words = std::iter::Peekable<std::str::Split<'static, char>>;

fn steps(words: &mut Words) -> Vec<Step> {
    let mut list = Vec::new();
    while let Some(word) = words.peek().copied() {
        if word == "]" || word.starts_with('}') {
            break;
        }
        words.next();
        if let Some(count) = word.strip_prefix('[') {
            list.push(Step::Repeat(Count::parse(count), steps(words)));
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
        } else if let Some(test) = word.strip_prefix('^') {
            list.push(Step::End(Test::parse(test)));
        } else if let Some((name, value)) = word.split_once('=') {
            list.push(value.parse().map_or(Step::Uncovered, |value| Step::Set(name, value)));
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
                "@" => Step::Field(name, Kind::Named),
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
                if matches!(sign, "=" | "!=") {
                    return Test::Text { name, text: right, is: sign == "=" };
                }
            }
        }
        Test::One(Vec::new())
    }

    fn met(&self, scope: &Scope, whole: &Whole) -> bool {
        match self {
            Test::All(tests) => tests.iter().all(|test| test.met(scope, whole)),
            Test::One(tests) => tests.iter().any(|test| test.met(scope, whole)),
            Test::Compare { name, mask, sign, value } => {
                let left = match *name {
                    "V" => i32::from(whole.last_version),
                    "L" => i32::from(scope.number),
                    field => whole.number(scope, field),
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
            Test::Text { name, text, is } => {
                let held = match *name {
                    "$class" => &whole.class_name,
                    field => scope.texts.get(field).map_or("", String::as_str),
                };
                (held == *text) == *is
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// What a layout refers to by name in one object.
struct Scope {
    number: i16,
    values: HashMap<&'static str, i32>,
    texts: HashMap<&'static str, String>,
}

impl Scope {
    fn new(number: i16) -> Self {
        Self { number, values: HashMap::new(), texts: HashMap::new() }
    }
}

/// What a layout refers to in the whole record.
struct Whole {
    class_name: String,
    last_version: i16,
    /// The numbers by their names with `$`.
    values: HashMap<&'static str, i32>,
}

impl Whole {
    fn number(&self, scope: &Scope, name: &str) -> i32 {
        let values = if name.starts_with('$') { &self.values } else { &scope.values };
        values.get(name).copied().unwrap_or(0)
    }

    fn set(&mut self, scope: &mut Scope, name: &'static str, number: i32) {
        let values = if name.starts_with('$') { &mut self.values } else { &mut scope.values };
        values.insert(name, number);
    }

    /// Keeps a value that the layout has a name for.
    fn note(&mut self, scope: &mut Scope, name: &'static str, value: &AecValue) {
        let number = match value {
            _ if name.is_empty() => return,
            AecValue::Version(value) | AecValue::Short(value) => i32::from(*value),
            AecValue::Bit(value) => i32::from(*value),
            AecValue::Byte(value) => i32::from(*value),
            AecValue::Long(value) => *value,
            AecValue::Reference(handle, _) => i32::from(!handle.is_null()),
            AecValue::Text(text) => {
                scope.texts.insert(name, text.clone());
                return;
            }
            _ => return,
        };
        self.set(scope, name, number);
    }
}

/// Goes through the fields of a layout in stored order, with values from
/// somewhere: a stored record, or a text that describes one.
trait Walk {
    fn layouts(&self) -> &'static Layouts;
    fn whole(&mut self) -> &mut Whole;
    fn value(&mut self, name: &'static str, kind: Kind) -> Result<AecValue, DxfError>;

    fn level(&mut self, class: &str, scope: &mut Scope, fields: &mut Vec<AecField>) -> Result<(), DxfError> {
        let level =
            self.layouts().levels.get(class).ok_or_else(|| invalid(format!("no layout for class {class}")))?;
        if let Some(base) = level.base {
            self.level(base, scope, fields)?;
        }
        self.steps(&level.steps, scope, fields).map(|_| ())
    }

    /// Whether the steps ended the repetition they are in.
    fn steps(
        &mut self,
        steps: &'static [Step],
        scope: &mut Scope,
        fields: &mut Vec<AecField>,
    ) -> Result<bool, DxfError> {
        for step in steps {
            match step {
                Step::Field(name, kind) => {
                    let value = self.value(name, *kind)?;
                    self.whole().note(scope, name, &value);
                    // One-letter names only serve the layout itself.
                    let name = if name.len() > 1 { name.trim_start_matches('$').to_string() } else { String::new() };
                    fields.push(AecField { name, value });
                }
                Step::Repeat(count, steps) => {
                    let count = match count {
                        Count::Fixed(count) => *count,
                        Count::Field(name, added) => match self.whole().number(scope, name) {
                            count if count < 0 => count,
                            count => count.saturating_add(*added),
                        },
                        Count::UntilEnd => i32::MAX,
                    };
                    for _ in 0..count {
                        if self.steps(steps, scope, fields)? {
                            break;
                        }
                    }
                }
                Step::When(test, met, other) => {
                    let steps = if test.met(scope, self.whole()) { met } else { other };
                    if self.steps(steps, scope, fields)? {
                        return Ok(true);
                    }
                }
                Step::End(test) => {
                    if test.met(scope, self.whole()) {
                        return Ok(true);
                    }
                }
                Step::Set(name, value) => self.whole().set(scope, name, *value),
                Step::Uncovered => return Err(invalid("the layouts do not cover this form")),
            }
        }
        Ok(false)
    }
}

/// Deepest nesting followed. Real records stay far below it.
const MAX_DEPTH: usize = 64;

struct Reading<'a> {
    reader: &'a mut DwgMergedReader,
    layouts: &'static Layouts,
    whole: Whole,
    depth: usize,
}

fn read_record(
    reader: &mut DwgMergedReader,
    class_name: &str,
    numbers: &SchemaNumbers,
) -> Result<AecRecord, DxfError> {
    let values = HashMap::from([
        ("$dwg_version", i32::from(reader.dxf_version().version_code())),
        ("$project_build", i32::from(numbers.project_build)),
    ]);
    let whole = Whole { class_name: class_name.to_string(), last_version: 0, values };
    let mut reading = Reading { reader, layouts: Layouts::of(class_name)?, whole, depth: 0 };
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
        let mut scope = Scope::new(number);
        let mut fields = Vec::new();
        self.level(class, &mut scope, &mut fields)?;
        self.depth -= 1;
        Ok(AecRecord { class_name: class.to_string(), class_tag, fields })
    }

    fn text(&mut self) -> Result<String, DxfError> {
        if self.reader.dxf_version() >= DxfVersion::AC1021 && self.reader.text_remaining_bits() <= 0 {
            return Err(invalid("the record holds fewer texts than its layout"));
        }
        Ok(self.reader.read_variable_text())
    }
}

impl Walk for Reading<'_> {
    fn layouts(&self) -> &'static Layouts {
        self.layouts
    }

    fn whole(&mut self) -> &mut Whole {
        &mut self.whole
    }

    fn value(&mut self, _: &'static str, kind: Kind) -> Result<AecValue, DxfError> {
        // A read past the end only flags the reader, so a long repeat over a
        // short record has to stop here.
        if self.reader.main_remaining_bits() <= 0 && !matches!(kind, Kind::Text | Kind::Reference) {
            return Err(invalid("the record is shorter than its layout"));
        }
        let reader = &mut *self.reader;
        let value = match kind {
            Kind::Version => {
                let version = reader.read_bit_short();
                if !(1..=80).contains(&version) {
                    return Err(invalid(format!("{version} is not a class version")));
                }
                self.whole.last_version = version;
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
                    let class = self
                        .layouts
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
            Kind::Named => {
                let class = self.text()?;
                AecValue::Object(Box::new(self.object(&class, 0, AecClassTag::Name)?))
            }
            Kind::Optional(class) => AecValue::Optional(if reader.read_bit() {
                Some(Box::new(self.object(class, 0, AecClassTag::Implied)?))
            } else {
                None
            }),
            Kind::Object(class) => {
                AecValue::Object(Box::new(self.object(class, 0, AecClassTag::Implied)?))
            }
        };
        self.reader.check_error()?;
        Ok(value)
    }
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// A bit double that keeps the sign of a zero.
fn write_real(writer: &mut DwgMergedWriter, value: f64) {
    if value == 0.0 && value.is_sign_negative() {
        writer.write_2bits(0);
        writer.write_raw_double(value);
    } else {
        writer.write_bit_double(value);
    }
}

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
            AecValue::Real(value) => write_real(writer, *value),
            AecValue::Point(value) => [value.x, value.y, value.z].into_iter().for_each(|value| write_real(writer, value)),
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
            AecValue::Object(object) => {
                if object.class_tag == AecClassTag::Name {
                    writer.write_variable_text(&object.class_name);
                }
                write_record(writer, references, object)?;
            }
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

/// A record of zeros: null points and references, empty texts and arrays.
#[cfg(test)]
pub(super) fn blank_record(class_name: &str) -> AecRecord {
    let mut reader = DwgMergedReader::new(vec![0; 1 << 14], DxfVersion::AC1018, 1 << 16);
    let whole = Whole { class_name: class_name.to_string(), last_version: 0, values: HashMap::new() };
    Reading { reader: &mut reader, layouts: Layouts::of(class_name).unwrap(), whole, depth: 0 }
        .object(class_name, 0, AecClassTag::Implied)
        .unwrap()
}

/// What an entity with this record reads as after it was written.
#[cfg(test)]
pub(super) fn written_record(record: &AecRecord, version: DxfVersion) -> Result<AecRecord, DxfError> {
    let mut document = CadDocument::new();
    document.version = version;
    let common = crate::entities::EntityCommon { handle: Handle::new(0x100), ..Default::default() };
    let body = encode(record, version, encoding(UNCONVERTED))?;
    let (raw, bits) = DwgObjectWriter::new(&document)?.new_aec_entity(500, &common, body);
    let data = ToolsetEntity::from_parts("TEST", record.class_name.clone(), None);
    with_entity_body(&data, version, raw, bits).native_record()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_word_is_known() {
        fn check(layouts: &Layouts, steps: &[Step], class: &str) {
            for step in steps {
                match step {
                    Step::Field(_, Kind::Optional(owned) | Kind::Object(owned)) => {
                        assert!(layouts.levels.contains_key(owned), "{class} owns {owned}");
                    }
                    Step::Field(..) | Step::Set(..) | Step::End(_) | Step::Uncovered => {}
                    Step::Repeat(_, steps) => check(layouts, steps, class),
                    Step::When(test, met, other) => {
                        assert!(!matches!(test, Test::One(tests) if tests.is_empty()), "{class}");
                        check(layouts, met, class);
                        check(layouts, other, class);
                    }
                }
            }
        }
        for layouts in &LAYOUTS {
            for (class, level) in &layouts.levels {
                check(layouts, &level.steps, class);
                assert!(level.base.is_none_or(|base| layouts.levels.contains_key(base)), "{class}");
                let known = LAYOUTS.iter().filter(|table| table.levels.contains_key(class)).count();
                assert_eq!(known, 1, "{class} is in two tables");
            }
        }
        #[cfg(feature = "aec")]
        assert_eq!(Layouts::of("AecDbWall").unwrap().numbers.get(&558), Some(&"AecImpDoor"));
    }
    #[cfg(feature = "mechanical")]
    #[test]
    fn a_note_changes_form_with_the_drawing_version() {
        let mut text = blank_record("AmdtNoteText");
        let mut inner = text.object("text").unwrap().clone();
        inner.set("text", AecValue::Text("M8 \\P drill".into()));
        inner.set("text_height", AecValue::Real(3.5));
        text.set("text", AecValue::Object(Box::new(inner)));
        let mut note = blank_record("AmdtNote");
        note.set("symbol_version", AecValue::Short(190));
        let count = note.fields.len() - 2;
        assert_eq!(note.fields[count].value, AecValue::Short(0));
        note.fields[count].value = AecValue::Short(1);
        note.fields.insert(count + 1, AecField { name: "text".into(), value: AecValue::Object(Box::new(text)) });
        assert_eq!(written_record(&note, DxfVersion::AC1027).unwrap(), note);
        written_record(&note, DxfVersion::AC1032).unwrap_err();
        let mut newer = note.clone();
        convert_note_texts(&mut newer, Some(DxfVersion::AC1027), DxfVersion::AC1032);
        assert_eq!(written_record(&newer, DxfVersion::AC1032).unwrap(), newer);
        convert_note_texts(&mut newer, Some(DxfVersion::AC1032), DxfVersion::AC1027);
        assert_eq!(newer, note);
    }

    #[cfg(feature = "mechanical")]
    #[test]
    fn a_form_the_layouts_do_not_cover_is_refused() {
        let mut symbol = blank_record("AcmSurfaceTexture");
        assert_eq!(written_record(&symbol, DxfVersion::AC1024).unwrap(), symbol);
        symbol.set("symbol_version", AecValue::Short(213));
        let after = symbol.fields.iter().position(|field| field.name == "symbol_standard").unwrap() + 1;
        symbol.fields.insert(after, AecField { name: String::new(), value: AecValue::Bit(false) });
        assert!(written_record(&symbol, DxfVersion::AC1024).unwrap_err().to_string().contains("do not cover"));
    }

    #[test]
    fn a_drawing_without_numbers_has_the_default() {
        assert_eq!(SchemaNumbers::of(&CadDocument::new()), SchemaNumbers::default());
    }
}
