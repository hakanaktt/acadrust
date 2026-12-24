//! The pieces a text in columns or with a frame is stored in before R2018.
//!
//! Formats older than R2018 have no fields for an MTEXT's columns: each column
//! is an MTEXT of its own, with its share of the contents, at the attachment
//! point of its own box. The first one names the others, in order, in its ACAD
//! extended data: `ACAD_MTEXT_COLUMNS_BEGIN`, 47 and the column count, a 1005
//! handle for each of them (null for an empty column),
//! `ACAD_MTEXT_COLUMNS_END`. The text frame is a closed polyline per column,
//! named the same way: `ACAD_MTEXT_TEXT_BORDERS_BEGIN`, 80 and the frame's
//! background flag, 46 and the factor of its offset, 81 and the number of
//! polylines, 5 and a 1005 handle for each, `ACAD_MTEXT_TEXT_BORDERS_END`.
//! Before R2007 the height given to the columns is there too:
//! `ACAD_MTEXT_DEFINED_HEIGHT_BEGIN`, 46 and the height,
//! `ACAD_MTEXT_DEFINED_HEIGHT_END`.
//!
//! Every column carries the formats that reach it from the one before, and a
//! paragraph that goes on in the next column has no break where it is cut, so
//! the contents one after the other are the contents of the text. When the
//! text has fields, every column has a field container of its own with its
//! part of the text and the fields in it.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::Write;
use std::ops::Range;

use crate::document::CadDocument;
use crate::entities::{DrawingDirection, EntityType, MText};
use crate::io::dwg::dwg_reader::{field_text, mtext_roundtrip_checksum, restored_text};
use crate::objects::{Field, ObjectType, XRecordValue};
use crate::types::{Handle, Vector3};
use crate::xdata::{ExtendedData, XDataValue};

const COLUMNS: &str = "ACAD_MTEXT_COLUMNS";
const FRAME: &str = "ACAD_MTEXT_TEXT_BORDERS";
const DEFINED_HEIGHT: &str = "ACAD_MTEXT_DEFINED_HEIGHT";
/// The background flag of a text frame.
const FRAME_FLAG: i32 = 0x10;
const ROUNDTRIP_KEY: &str = "ACAD_MTEXT_2008_RT";

/// The entities a text is stored in besides its first column.
#[derive(Default)]
pub(crate) struct Pieces {
    /// The MTEXTs of the other columns, in order, without the empty ones.
    columns: Vec<Handle>,
    /// The polylines of the text frame.
    frame: Vec<Handle>,
}

impl Pieces {
    /// The pieces `entity` names, those that are in the same block. A frame
    /// counts for a copy in an anonymous block (`in_block`), which goes away
    /// with it; beside a text stored in place its polylines stay, as there is
    /// no other frame to write in the formats older than R2018.
    pub(crate) fn of(document: &CadDocument, entity: &EntityType, in_block: bool) -> Self {
        let EntityType::MText(mtext) = entity else {
            return Self::default();
        };
        let first = &mtext.common;
        let named = |name, is_piece: fn(&EntityType) -> bool| {
            handles(acad_values(mtext), name)
                .filter(|&piece| {
                    piece != first.handle
                        && document.get_entity(piece).is_some_and(|entity| {
                            is_piece(entity) && entity.common().owner_handle == first.owner_handle
                        })
                })
                .collect()
        };
        Self {
            columns: named(COLUMNS, |entity| matches!(entity, EntityType::MText(_))),
            frame: if in_block {
                named(FRAME, |entity| matches!(entity, EntityType::LwPolyline(_)))
            } else {
                Vec::new()
            },
        }
    }

    pub(crate) fn handles(&self) -> impl Iterator<Item = Handle> + '_ {
        self.columns.iter().chain(&self.frame).copied()
    }
}

/// The other columns an MTEXT names in ACAD extended data, whether or not they
/// exist.
pub(crate) fn named_columns(values: &[XDataValue]) -> impl Iterator<Item = Handle> + '_ {
    handles(values, COLUMNS)
}

fn acad_values(mtext: &MText) -> &[XDataValue] {
    mtext
        .common
        .extended_data
        .get_record("ACAD")
        .map_or(&[], |record| &record.values)
}

/// Where the block `name` is in ACAD extended data, with its two marks.
fn block(values: &[XDataValue], name: &str) -> Option<Range<usize>> {
    let mark = |end: &str| {
        values.iter().position(
            |value| matches!(value, XDataValue::String(s) if s.strip_prefix(name) == Some(end)),
        )
    };
    let (begin, end) = (mark("_BEGIN")?, mark("_END")?);
    (begin < end).then_some(begin..end + 1)
}

/// The handles in the block `name`, without null ones.
fn handles<'a>(values: &'a [XDataValue], name: &str) -> impl Iterator<Item = Handle> + 'a {
    values[block(values, name).unwrap_or_default()]
        .iter()
        .filter_map(|value| match value {
            XDataValue::Handle(handle) if !handle.is_null() => Some(*handle),
            _ => None,
        })
}

/// The real number after the group code `code` in the block `name`.
fn real(values: &[XDataValue], name: &str, code: i16) -> Option<f64> {
    values[block(values, name)?]
        .windows(2)
        .find_map(|pair| match pair {
            [XDataValue::Integer16(found), XDataValue::Real(value)] if *found == code => {
                Some(*value)
            }
            _ => None,
        })
}

/// `entity` as the one object it is stored in `pieces` of: an MTEXT with the
/// contents of all its columns, placed as a whole, with its frame, and without
/// the names of those pieces. Any other entity as it is.
pub(crate) fn whole<'a>(
    document: &CadDocument,
    entity: &'a EntityType,
    pieces: &Pieces,
) -> Cow<'a, EntityType> {
    let EntityType::MText(first) = entity else {
        return Cow::Borrowed(entity);
    };
    let mut text = first.clone();
    if !pieces.columns.is_empty() {
        text.value = columns(document, first, pieces)
            .map(|column| contents(document, column))
            .collect();
    }
    let values = acad_values(first);
    text.rectangle_height = first
        .rectangle_height
        .or_else(|| real(values, DEFINED_HEIGHT, 46));
    if text.column_data.column_type != 0 {
        place_columns(&mut text);
    }
    if !pieces.frame.is_empty() {
        text.background_fill_flags |= FRAME_FLAG;
        text.background_scale = real(values, FRAME, 46).unwrap_or(text.background_scale);
    }
    let data = &mut text.common.extended_data;
    unname(data, COLUMNS);
    if !pieces.frame.is_empty() {
        unname(data, FRAME);
    }
    Cow::Owned(EntityType::MText(text))
}

/// Take the block `name` out of the ACAD extended data.
fn unname(data: &mut ExtendedData, name: &str) {
    let mut emptied = false;
    for record in data.records_mut() {
        if record.application_name.eq_ignore_ascii_case("ACAD") {
            if let Some(range) = block(&record.values, name) {
                record.values.drain(range);
                emptied = record.values.is_empty();
            }
        }
    }
    if emptied {
        data.remove_record("ACAD");
    }
}

/// Give a text the width and the insertion point of all its columns together:
/// it has those of its first column, whose box is `width` wide and whose
/// insertion point is at the attachment point of that box.
fn place_columns(text: &mut MText) {
    let columns = &text.column_data;
    let others = f64::from(columns.column_count.max(1) - 1);
    let step = columns.width + columns.gutter;
    text.rectangle_width = columns.width + others * step;

    let x_axis = text
        .dwg_x_direction
        .unwrap_or_else(|| Vector3::new(text.rotation.cos(), text.rotation.sin(), 0.0))
        .normalize();
    let attachment = text.attachment_point as i32 - 1;
    // The columns go along the text; those of a text written from top to
    // bottom, down.
    let (axis, side) = match text.drawing_direction {
        DrawingDirection::TopToBottom => (x_axis.cross(&text.normal), attachment / 3),
        _ => (x_axis, attachment % 3),
    };
    // From the first column's place to the text's, in columns: none, half of
    // the others or all of them. With reversed flow the first one is last.
    let first = if columns.flow_reversed { others } else { 0.0 };
    let along = f64::from(side) / 2.0 * others - first;
    text.insertion_point = text.insertion_point + axis * (along * step);
}

/// The MTEXTs of the columns, in order.
fn columns<'a>(
    document: &'a CadDocument,
    first: &'a MText,
    pieces: &'a Pieces,
) -> impl Iterator<Item = &'a MText> {
    let others = pieces
        .columns
        .iter()
        .filter_map(|&column| match document.get_entity(column) {
            Some(EntityType::MText(mtext)) => Some(&**mtext),
            _ => None,
        });
    std::iter::once(first).chain(others)
}

/// A column's contents: those its 2008+ round-trip record keeps, the only
/// ones that have the breaks between columns, else its own.
fn contents(document: &CadDocument, column: &MText) -> String {
    restored_text(document, column, &column.value).unwrap_or_else(|| column.value.clone())
}

/// Give `text`, whose first column is the MTEXT `first`, the fields of all its
/// columns: in the field container of the first one, with the contents of
/// `text`. The other columns' containers go, and so does the first one's
/// round-trip record, which knows that column only.
pub(crate) fn join_fields(document: &mut CadDocument, first: Handle, pieces: &Pieces, text: &str) {
    if pieces.columns.is_empty() {
        return;
    }
    let Some(EntityType::MText(mtext)) = document.get_entity(first) else {
        return;
    };
    let container = field_container(document, mtext);
    let extension = mtext.common.xdictionary_handle;

    let mut code = String::new();
    let mut fields = Vec::new();
    let mut containers = Vec::new();
    for column in columns(document, mtext, pieces) {
        let contents = contents(document, column);
        let own = field_container(document, column);
        let recorded = roundtrip_field(document, column);
        // The container that says what the column shows.
        let source = [recorded, own].into_iter().flatten().find_map(|container| {
            let shown = field_text(document, container)?;
            stored_field(document, container).filter(|_| shown == contents)
        });
        match source {
            Some(source) => {
                push_renumbered(&mut code, &source.code, fields.len());
                // The fields in the record are copies of the column's own.
                let own = own
                    .and_then(|own| stored_field(document, own))
                    .filter(|own| same_fields(document, own, source));
                fields.extend(&own.unwrap_or(source).child_fields);
            }
            None => code.push_str(&contents),
        }
        containers.extend([recorded, own].into_iter().flatten());
    }

    if let Some(ObjectType::Dictionary(entries)) =
        extension.and_then(|extension| document.objects.get_mut(&extension))
    {
        if let Some(record) = entries.remove(ROUNDTRIP_KEY) {
            document.objects.remove(&record);
        }
    }
    if let Some(container) = container {
        let mut kept = with_descendants(document, &fields);
        kept.insert(container);
        let gone: Vec<Handle> = with_descendants(document, &containers)
            .difference(&kept)
            .copied()
            .collect();
        document.remove_fields(&gone);
        set_field(document, container, code, fields, text);
    }
}

/// Make the field container `container` stand for `text`: `code` with `fields`.
fn set_field(
    document: &mut CadDocument,
    container: Handle,
    code: String,
    fields: Vec<Handle>,
    text: &str,
) {
    for field in &fields {
        if let Some(ObjectType::Field(field)) = document.objects.get_mut(field) {
            field.owner = container;
        }
        if let Some(field) = document.fields.get_mut(field) {
            field.owner = container;
        }
    }
    if let Some(field) = document.fields.get_mut(&container) {
        field.code.clone_from(&code);
    }
    if let Some(ObjectType::Field(field)) = document.objects.get_mut(&container) {
        field.code = code;
        field.child_fields = fields;
        for value in &mut field.child_values {
            if value.key == "ACFD_FIELDTEXT_CHECKSUM" {
                value.value.numeric_value = mtext_roundtrip_checksum(text);
            }
        }
        // That of the legacy contents of the first column.
        field
            .child_values
            .retain(|value| value.key != "ACFD_PRE2008_FIELDTEXT_CHECKSUM");
    }
}

fn stored_field(document: &CadDocument, handle: Handle) -> Option<&Field> {
    match document.objects.get(&handle) {
        Some(ObjectType::Field(field)) => Some(field),
        _ => None,
    }
}

/// Whether the child fields of `a` are those of `b`, by their codes.
fn same_fields(document: &CadDocument, a: &Field, b: &Field) -> bool {
    let code = |&field: &Handle| stored_field(document, field).map(|field| &field.code);
    a.child_fields.len() == b.child_fields.len()
        && a.child_fields.iter().zip(&b.child_fields).all(|(a, b)| code(a) == code(b))
}

/// The entry `key` of a dictionary.
fn entry(document: &CadDocument, dictionary: Handle, key: &str) -> Option<Handle> {
    match document.objects.get(&dictionary) {
        Some(ObjectType::Dictionary(entries)) => entries.get(key),
        _ => None,
    }
}

/// The `_text` field of an MTEXT: `ACAD_FIELD`, `TEXT` in its extension
/// dictionary.
fn field_container(document: &CadDocument, mtext: &MText) -> Option<Handle> {
    let fields = entry(document, mtext.common.xdictionary_handle?, "ACAD_FIELD")?;
    entry(document, fields, "TEXT").filter(|&field| stored_field(document, field).is_some())
}

/// The `_text` field in an MTEXT's 2008+ round-trip record.
fn roundtrip_field(document: &CadDocument, mtext: &MText) -> Option<Handle> {
    let record = entry(document, mtext.common.xdictionary_handle?, ROUNDTRIP_KEY)?;
    let Some(ObjectType::XRecord(record)) = document.objects.get(&record) else {
        return None;
    };
    record.entries.iter().find_map(|entry| match entry.value {
        XRecordValue::Handle(field) if entry.code == 360 => {
            stored_field(document, field).map(|_| field)
        }
        _ => None,
    })
}

/// `fields` with the child fields under them.
fn with_descendants(document: &CadDocument, fields: &[Handle]) -> HashSet<Handle> {
    let mut found = HashSet::new();
    let mut pending = fields.to_vec();
    while let Some(field) = pending.pop() {
        if found.insert(field) {
            if let Some(field) = stored_field(document, field) {
                pending.extend(&field.child_fields);
            }
        }
    }
    found
}

/// Append a field code with each `%<\_FldIdx N>%` counted from `base`.
fn push_renumbered(out: &mut String, code: &str, base: usize) {
    const INDEX: &str = "%<\\_FldIdx ";
    let mut rest = code;
    while let Some((before, after)) = rest.split_once(INDEX) {
        out.push_str(before);
        out.push_str(INDEX);
        rest = after;
        if let Some((index, tail)) = after.split_once(">%") {
            if let Ok(index) = index.trim().parse::<usize>() {
                _ = write!(out, "{}>%", base + index);
                rest = tail;
            }
        }
    }
    out.push_str(rest);
}
