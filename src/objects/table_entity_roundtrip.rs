//! A DXF file keeps a table's modern content (cell value types, data
//! formats, content formats) outside the ACAD_TABLE record: in a TABLECONTENT
//! object reached through the table's extension dictionary
//! (`ACAD_XREC_ROUNDTRIP` → XRECORD `ACAD_ROUNDTRIP_2008_TABLE_ENTITY` → 360).
//! The table record itself carries only the older cell layout, which has no
//! data type. DWG files keep that content inside the table record.

use crate::document::CadDocument;
use crate::entities::table::{
    BreakFlowDirection, BreakOptionFlags, CellStylePropertyFlags as P, CellType, CellValueType,
    Table, TableCellContentType,
};
use crate::entities::{EntityType, TableBreakData, TableBreakRange};
use crate::io::read::{push_read_diagnostic, ReadDiagnostic, ReadStage};
use crate::objects::{
    DataObject, DataObjectData, ObjectType, TableGeometry, TableGeometryCell, XRecord, XRecordEntry,
    XRecordValue,
};
use crate::types::{Handle, Vector3};
use std::collections::HashMap;

const RECORD_KEY: &str = "ACAD_XREC_ROUNDTRIP";
const MARKER: &str = "ACAD_ROUNDTRIP_2008_TABLE_ENTITY";

fn table_section(record: &XRecord) -> Option<std::ops::Range<usize>> {
    let start = record
        .entries
        .iter()
        .position(|entry| entry.code == 102 && entry.value.as_string() == Some(MARKER))?;
    let end = record.entries[start + 1..]
        .iter()
        .position(|entry| entry.code == 102)
        .map_or(record.entries.len(), |offset| start + 1 + offset);
    Some(start..end)
}

/// A table's roundtrip record.
fn roundtrip_record(document: &CadDocument, table: Handle) -> Option<Handle> {
    let dictionary = document.extension_dictionary_handle(table)?;
    let Some(ObjectType::Dictionary(entries)) = document.objects.get(&dictionary) else {
        return None;
    };
    let record = entries.get(RECORD_KEY)?;
    matches!(document.objects.get(&record), Some(ObjectType::XRecord(_))).then_some(record)
}

/// The handle a table's roundtrip record keeps under `code` (360 the
/// content object, 361 the geometry object).
fn roundtrip_entry(document: &CadDocument, table: Handle, code: i32) -> Option<Handle> {
    let Some(ObjectType::XRecord(record)) =
        document.objects.get(&roundtrip_record(document, table)?)
    else {
        return None;
    };
    record.entries[table_section(record)?]
        .iter()
        .find(|entry| entry.code == code)
        .and_then(|entry| match entry.value {
            XRecordValue::Handle(handle) => Some(handle),
            _ => None,
        })
}

/// The breaks of a table, as its record in a DWG from R2010 on holds them.
#[derive(Default, PartialEq)]
struct Breaks {
    options: BreakOptionFlags,
    direction: BreakFlowDirection,
    spacing: f64,
    data: Vec<TableBreakData>,
    ranges: Vec<TableBreakRange>,
}

impl Breaks {
    fn of(table: &Table) -> Self {
        Self {
            options: table.break_options,
            direction: table.break_flow_direction,
            spacing: table.break_spacing,
            data: table.break_data.clone(),
            ranges: table.break_ranges.clone(),
        }
    }

    /// A whole table has a spacing and the range of all its rows as well.
    fn is_broken(&self) -> bool {
        !self.options.is_empty() || self.ranges.len() > 1
    }

    /// The breaks a roundtrip section has after its 70, which is 1 for a
    /// broken table.
    fn read(section: &[XRecordEntry]) -> Option<Self> {
        let start = section.iter().position(|entry| entry.code == 70)?;
        if section[start].value.as_i32() != Some(1) {
            return None;
        }
        let mut entries = section[start + 1..].iter();
        let mut next = |code: i32| {
            let entry = entries.next().filter(|entry| entry.code == code);
            entry.map(|entry| &entry.value)
        };
        let mut breaks = Self {
            options: BreakOptionFlags::from_bits_retain(next(90)?.as_i32()? as u32),
            direction: BreakFlowDirection::from(next(90)?.as_i32()? as u8),
            spacing: next(40)?.as_double()?,
            ..Self::default()
        };
        // Two numbers of unknown meaning, 2 and 0 in AutoCAD's files.
        next(90)?; next(90)?;
        for _ in 0..next(90)?.as_i32()? {
            let (x, y, z) = next(10)?.as_point3d()?;
            breaks.data.push(TableBreakData {
                position: Vector3::new(x, y, z),
                height: next(40)?.as_double()?,
                flags: next(90)?.as_i32()?,
            });
        }
        for _ in 0..next(90)?.as_i32()? {
            let (x, y, z) = next(10)?.as_point3d()?;
            breaks.ranges.push(TableBreakRange {
                position: Vector3::new(x, y, z),
                start_row: next(90)?.as_i32()?,
                end_row: next(90)?.as_i32()?,
            });
        }
        Some(breaks)
    }

    fn entries(&self) -> Vec<XRecordEntry> {
        let long = |value| XRecordEntry::int32(90, value);
        let point = |at: Vector3| XRecordEntry::point3d(10, at.x, at.y, at.z);
        let mut entries = vec![
            XRecordEntry::int16(70, 1),
            long(self.options.bits() as i32),
            long(self.direction as i32),
            XRecordEntry::double(40, self.spacing),
            long(2),
            long(0),
            long(self.data.len() as i32),
        ];
        for data in &self.data {
            entries.push(point(data.position));
            entries.push(XRecordEntry::double(40, data.height));
            entries.push(long(data.flags));
        }
        entries.push(long(self.ranges.len() as i32));
        for range in &self.ranges {
            entries.push(point(range.position));
            entries.push(long(range.start_row));
            entries.push(long(range.end_row));
        }
        entries
    }
}

/// The breaks in a table's roundtrip record; none for a whole table, for a
/// record of another form, and where further tables draw rows that this one
/// does not have.
fn record_breaks(document: &CadDocument, table: &Table) -> Option<Breaks> {
    let record = roundtrip_record(document, table.common.handle)?;
    let Some(ObjectType::XRecord(record)) = document.objects.get(&record) else {
        return None;
    };
    let section = &record.entries[table_section(record)?];
    let breaks = Breaks::read(section)?;
    let has_rows = |range: &TableBreakRange| (range.end_row as i64) < table.rows.len() as i64;
    let whole =
        !section.iter().any(|entry| entry.code == 330) && breaks.ranges.iter().all(has_rows);
    whole.then_some(breaks)
}

/// What a whole table's roundtrip section has after the content object.
fn whole_entries(table: &Table) -> Vec<XRecordEntry> {
    vec![
        XRecordEntry::int16(70, 2),
        XRecordEntry::int32(90, 1),
        XRecordEntry::point3d(10, 0.0, 0.0, 0.0),
        XRecordEntry::int32(90, 0),
        XRecordEntry::int32(90, table.rows.len().saturating_sub(1) as i32),
    ]
}

/// Brings the breaks in a table's roundtrip record up to date with the
/// table. The further tables that draw the parts of a broken one stay in it
/// while they are in the drawing.
fn store_breaks(document: &mut CadDocument, table: &Table) {
    let handle = table.common.handle;
    let breaks = Breaks::of(table);
    let broken = breaks.is_broken();
    // A record whose breaks the table did not take is left alone.
    if !broken && record_breaks(document, table).is_none() {
        return;
    }
    let Some(record) = roundtrip_record(document, handle) else {
        return;
    };
    let Some(ObjectType::XRecord(xrecord)) = document.objects.get(&record) else {
        return;
    };
    let Some(range) = table_section(xrecord) else {
        return;
    };
    let section = &xrecord.entries[range.clone()];
    if broken && Breaks::read(section).as_ref() == Some(&breaks) {
        return;
    }
    let Some(from) = section.iter().position(|entry| entry.code == 70) else {
        return;
    };
    let mut entries = section[..from].to_vec();
    if broken {
        entries.extend(breaks.entries());
        let parts: Vec<&XRecordEntry> = section
            .iter()
            .filter(|entry| entry.code == 330)
            .filter(|entry| {
                let part = entry.value.as_handle();
                part.is_some_and(|part| document.get_entity(part).is_some())
            })
            .collect();
        entries.push(XRecordEntry::int32(90, parts.len() as i32));
        entries.extend(parts.into_iter().cloned());
    } else {
        entries.extend(whole_entries(table));
    }
    entries.extend(section.iter().filter(|entry| entry.code == 361).cloned());
    if let Some(ObjectType::XRecord(xrecord)) = document.objects.get_mut(&record) {
        xrecord.entries.splice(range, entries);
        xrecord.entries_complete = true;
        xrecord.synchronize_object_references();
    }
}

/// The table content object a table's roundtrip record points to.
fn roundtrip_content(document: &CadDocument, table: Handle) -> Option<Handle> {
    let content = roundtrip_entry(document, table, 360)?;
    matches!(
        document.objects.get(&content),
        Some(ObjectType::TableContent(_))
    )
    .then_some(content)
}

/// The table geometry object a table's roundtrip record points to.
fn roundtrip_geometry(document: &CadDocument, table: Handle) -> Option<Handle> {
    let geometry = roundtrip_entry(document, table, 361)?;
    matches!(
        document.objects.get(&geometry),
        Some(ObjectType::DataObject(DataObject {
            data: DataObjectData::TableGeometry(_),
            ..
        }))
    )
    .then_some(geometry)
}

/// Where the contents of each cell sit, row by row, as the geometry object
/// keeps it.
fn table_geometry(table: &Table) -> TableGeometry {
    TableGeometry {
        rows: table.rows.len() as i32,
        columns: table.columns.len() as i32,
        cells: table
            .rows
            .iter()
            .flat_map(|row| row.cells.iter())
            .map(|cell| TableGeometryCell {
                geometry_data_flag: cell.geometry_data_flag,
                width_with_gap: cell.geometry_width_with_gap,
                height_with_gap: cell.geometry_height_with_gap,
                table_geometry: Handle::NULL,
                geometry: cell.geometries.clone(),
            })
            .collect(),
    }
}

fn table_handles(document: &CadDocument) -> Vec<Handle> {
    document
        .entities()
        .filter_map(|entity| match entity {
            EntityType::Table(table) => Some(table.common.handle),
            _ => None,
        })
        .collect()
}

/// Key of the root dictionary's recompose record.
const RECOMPOSE_KEY: &str = "ACDB_RECOMPOSE_DATA";

/// Before a DXF write, after the table styles' cell style maps and the
/// tables' roundtrip records are in place: the root dictionary's recompose
/// record lists the table styles and tables that keep their R2010+ data in
/// those records. A reader rebuilds only the objects listed there; a table
/// style left out loses every cell style beyond title, header and data.
pub(crate) fn prepare_table_recompose_data(document: &mut std::borrow::Cow<'_, CadDocument>) {
    let in_dictionary = |document: &CadDocument, owner: Handle, key: &str| {
        document
            .extension_dictionary_handle(owner)
            .and_then(|dictionary| match document.objects.get(&dictionary) {
                Some(ObjectType::Dictionary(entries)) => entries.get(key),
                _ => None,
            })
            .is_some()
    };
    let mut targets: Vec<Handle> = document
        .objects
        .iter()
        .filter_map(|(handle, object)| match object {
            ObjectType::TableStyle(_)
                if in_dictionary(document, *handle, super::table_style::CELL_STYLE_MAP_KEY) =>
            {
                Some(*handle)
            }
            _ => None,
        })
        .collect();
    targets.sort();
    targets.extend(
        table_handles(document)
            .into_iter()
            .filter(|table| roundtrip_record(document, *table).is_some()),
    );
    let root = document.header.named_objects_dict_handle;
    let existing = document
        .named_objects_dictionary()
        .and_then(|dictionary| dictionary.get(RECOMPOSE_KEY));
    // AutoCAD lists other objects too (MTEXT, multiline attributes, MESH):
    // keep the ones read with the record that are still in the drawing. Table
    // styles and tables are listed from their current data above.
    if let Some(Some(ObjectType::XRecord(record))) =
        existing.map(|record| document.objects.get(&record))
    {
        // Attributes live in their insert, not in the entity index.
        let attributes: std::collections::HashSet<Handle> = document
            .entities()
            .filter_map(|entity| match entity {
                EntityType::Insert(insert) => Some(insert),
                _ => None,
            })
            .flat_map(|insert| insert.attributes.iter().map(|a| a.common.handle))
            .collect();
        let kept: Vec<Handle> = record
            .entries
            .iter()
            .filter(|entry| entry.code == 330)
            .filter_map(|entry| match entry.value {
                XRecordValue::Handle(handle) => Some(handle),
                _ => None,
            })
            .filter(|handle| !targets.contains(handle))
            .filter(|handle| match document.objects.get(handle) {
                Some(ObjectType::TableStyle(_)) => false,
                Some(_) => true,
                None => match document.get_entity(*handle) {
                    Some(EntityType::Table(_)) => false,
                    Some(_) => true,
                    None => attributes.contains(handle),
                },
            })
            .collect();
        targets.extend(kept);
        targets.sort();
        targets.dedup();
        // Preserve the original record when only its ordering would change.
        // A truly empty input record is different from a list whose last
        // target was just deleted. In the latter case remove it below.
        if record.entries.is_empty() && targets.is_empty() {
            return;
        }
        if let Some((version, refs)) = record.entries.split_first() {
            if *version == XRecordEntry::int32(90, 1) && refs.len() == targets.len() {
                let mut original: Vec<_> = refs
                    .iter()
                    .filter_map(|entry| match entry.value {
                        XRecordValue::Handle(h) if entry.code == 330 => Some(h),
                        _ => None,
                    })
                    .collect();
                original.sort();
                if original == targets {
                    return;
                }
            }
        }
    }
    let entries: Vec<XRecordEntry> = std::iter::once(XRecordEntry::int32(90, 1))
        .chain(targets.iter().map(|handle| XRecordEntry::handle(330, *handle)))
        .collect();
    let current = existing.and_then(|record| match document.objects.get(&record) {
        Some(ObjectType::XRecord(record)) => Some(&record.entries),
        _ => None,
    });
    if targets.is_empty() && existing.is_none() || current == Some(&entries) {
        return;
    }
    let document = document.to_mut();
    if targets.is_empty() {
        if let Some(dictionary) = document.named_objects_dictionary_mut() {
            dictionary.remove(RECOMPOSE_KEY);
        }
        if let Some(record) = existing {
            document.objects.remove(&record);
        }
        return;
    }
    let handle = match existing {
        Some(record) if matches!(document.objects.get(&record), Some(ObjectType::XRecord(_))) => {
            record
        }
        _ => document.allocate_handle(),
    };
    let mut record = XRecord::named(RECOMPOSE_KEY);
    record.handle = handle;
    record.owner = root;
    record.reactors = vec![root];
    record.cloning_flags = crate::objects::DictionaryCloningFlags::KeepExisting;
    for entry in entries {
        record.add_entry(entry);
    }
    record.synchronize_object_references();
    document.objects.insert(handle, ObjectType::XRecord(record));
    if existing != Some(handle) {
        if let Some(dictionary) = document.named_objects_dictionary_mut() {
            dictionary.remove(RECOMPOSE_KEY);
            dictionary.add_entry(RECOMPOSE_KEY, handle);
        }
    }
}

/// Completes the legacy DXF entity from its associated content and geometry.
pub(crate) fn restore_table_entity_roundtrip(
    document: &mut CadDocument,
    diagnostics: &mut Vec<ReadDiagnostic>,
) {
    for handle in table_handles(document) {
        let content = roundtrip_entry(document, handle, 360).and_then(|target| {
            if let Some(ObjectType::TableContent(content)) = document.objects.get(&target) {
                return Some(content.clone());
            }
            diagnose(
                diagnostics,
                handle,
                format!("Invalid TABLECONTENT target {target:?}"),
            );
            None
        });
        let geometry = roundtrip_entry(document, handle, 361).and_then(|target| {
            if let Some(ObjectType::DataObject(DataObject {
                data: DataObjectData::TableGeometry(geometry),
                ..
            })) = document.objects.get(&target)
            {
                return Some(geometry.clone());
            }
            diagnose(
                diagnostics,
                handle,
                format!("Invalid TABLEGEOMETRY target {target:?}"),
            );
            None
        });
        let breaks = match document.get_entity(handle) {
            Some(EntityType::Table(table)) => record_breaks(document, table),
            _ => None,
        };
        let Some(EntityType::Table(table)) = document.get_entity_mut(handle) else {
            continue;
        };
        if let Some(breaks) = breaks {
            table.break_options = breaks.options;
            table.break_flow_direction = breaks.direction;
            table.break_spacing = breaks.spacing;
            table.break_data = breaks.data;
            table.break_ranges = breaks.ranges;
        }
        if let Some(content) = content {
            if same_shape(table, &content) {
                merge_contents(table, &content);
            } else {
                diagnose(
                    diagnostics,
                    handle,
                    "TABLECONTENT dimensions do not match ACAD_TABLE",
                );
            }
        }
        if let Some(geometry) = geometry {
            if geometry.columns as usize == table.columns.len()
                && geometry.rows as usize == table.rows.len()
                && geometry.cells.len()
                    == table.rows.iter().map(|row| row.cells.len()).sum::<usize>()
            {
                merge_geometry(table, &geometry);
            } else {
                diagnose(
                    diagnostics,
                    handle,
                    "TABLEGEOMETRY dimensions do not match ACAD_TABLE",
                );
            }
        }
    }
}

/// Whether `content` has the table's rows, columns and cells of each row.
fn same_shape(table: &Table, content: &Table) -> bool {
    content.columns.len() == table.columns.len()
        && content.rows.len() == table.rows.len()
        && content
            .rows
            .iter()
            .zip(&table.rows)
            .all(|(source, target)| source.cells.len() == target.cells.len())
}

/// A DWG table entity shows a cell with several items as one anonymous
/// stand-in block; the items are in the table's TABLECONTENT record. Put them
/// back in those cells only, and leave the rest of the entity as it is.
pub(crate) fn restore_dwg_mixed_cells(document: &mut CadDocument) {
    for handle in table_handles(document) {
        let Some(ObjectType::TableContent(content)) =
            roundtrip_entry(document, handle, 360).and_then(|target| document.objects.get(&target))
        else {
            continue;
        };
        let Some(EntityType::Table(table)) = document.get_entity(handle) else {
            continue;
        };
        if !same_shape(table, content) {
            continue;
        }
        let anonymous = |block: Handle| {
            document
                .block_records
                .iter()
                .any(|record| record.handle == block && record.is_anonymous())
        };
        let mut restored = Vec::new();
        for (r, (row, source_row)) in table.rows.iter().zip(&content.rows).enumerate() {
            for (c, (cell, source)) in row.cells.iter().zip(&source_row.cells).enumerate() {
                let mut blocks = cell.contents.iter().filter_map(|item| item.block_handle);
                // R2007 adds an empty text beside the stand-in; any other item,
                // a number included, belongs to the cell.
                let stand_in_only = cell.contents.iter().all(|item| {
                    item.block_handle.is_some()
                        || (item.content_type == TableCellContentType::Value
                            && item.field_handle.is_none()
                            && matches!(
                                item.value.value_type,
                                CellValueType::Unknown | CellValueType::String
                            )
                            && item.value.display().is_empty())
                });
                if source.contents.len() > 1
                    && stand_in_only
                    && blocks.next().is_some_and(anonymous)
                    && blocks.next().is_none()
                {
                    restored.push((r, c, source.contents.clone()));
                }
            }
        }
        let Some(EntityType::Table(table)) = document.get_entity_mut(handle) else {
            continue;
        };
        for (r, c, contents) in restored {
            let cell = &mut table.rows[r].cells[c];
            // As the DWG reader types a cell: a block item makes a block cell.
            cell.cell_type = if contents
                .iter()
                .any(|item| item.content_type == TableCellContentType::Block)
            {
                CellType::Block
            } else {
                CellType::Text
            };
            cell.contents = contents;
        }
    }
}

fn diagnose(diagnostics: &mut Vec<ReadDiagnostic>, table: Handle, message: impl Into<String>) {
    let mut diagnostic = ReadDiagnostic::new("invalid-table-adjunct", ReadStage::Objects, message);
    diagnostic.section = Some("OBJECTS".into());
    diagnostic.record_type = Some("ACAD_TABLE".into());
    diagnostic.record_handle = Some(table.value());
    push_read_diagnostic(diagnostics, diagnostic);
}

fn merge_geometry(table: &mut Table, geometry: &TableGeometry) {
    let cells = table.rows.iter_mut().flat_map(|row| row.cells.iter_mut());
    for (cell, from) in cells.zip(&geometry.cells) {
        if cell.geometry_width_with_gap == 0.0 && cell.geometries.is_empty() {
            cell.geometry_data_flag = from.geometry_data_flag;
            cell.geometry_width_with_gap = from.width_with_gap;
            cell.geometry_height_with_gap = from.height_with_gap;
            cell.geometries = from.geometry.clone();
        }
    }
}

fn merge_contents(table: &mut Table, content: &Table) {
    table.name.clone_from(&content.name);
    table.description.clone_from(&content.description);
    table.field_handles.clone_from(&content.field_handles);
    table.base_style.clone_from(&content.base_style);
    table.empty_base_style_type = content.empty_base_style_type;
    for (column, source) in table.columns.iter_mut().zip(&content.columns) {
        column.name.clone_from(&source.name);
        column.style.clone_from(&source.style);
        column.empty_style_type = source.empty_style_type;
        column.style_id = source.style_id;
        column.custom_data = source.custom_data;
        column
            .custom_data_items
            .clone_from(&source.custom_data_items);
    }
    for (row, source_row) in table.rows.iter_mut().zip(&content.rows) {
        row.style.clone_from(&source_row.style);
        row.empty_style_type = source_row.empty_style_type;
        row.style_id = source_row.style_id;
        row.custom_data = source_row.custom_data;
        row.custom_data_items
            .clone_from(&source_row.custom_data_items);
        for (cell, source) in row.cells.iter_mut().zip(&source_row.cells) {
            cell.style_id = source.style_id;
            cell.empty_style_type = source.empty_style_type;
            cell.tooltip.clone_from(&source.tooltip);
            cell.state |= source.state;
            cell.custom_data = source.custom_data;
            cell.custom_data_items.clone_from(&source.custom_data_items);
            cell.has_linked_data = source.has_linked_data;
            cell.data_link_handle = source.data_link_handle;
            cell.data_link_rows = source.data_link_rows;
            cell.data_link_columns = source.data_link_columns;
            cell.data_link_unknown = source.data_link_unknown;
            // The table record gives every cell an empty text; the content
            // object tells which cells hold no content at all.
            if source.contents.is_empty()
                && cell.contents.iter().all(|c| {
                    c.block_handle.is_none()
                        && c.field_handle.is_none()
                        && c.value.display().is_empty()
                })
            {
                cell.contents.clear();
            }
            // The legacy entity has only one slot and may put a generated
            // display block there. The modern record holds the authored items.
            if source.contents.len() > 1
                || source.contents.first().is_some_and(|item| {
                    matches!(
                        item.content_type,
                        TableCellContentType::Block | TableCellContentType::Field
                    )
                })
            {
                // The content's field is a copy: the cell keeps its own.
                let own = cell.contents.first().and_then(|item| item.field_handle);
                cell.contents.clone_from(&source.contents);
                if let Some(item) = cell
                    .contents
                    .iter_mut()
                    .find(|item| item.field_handle.is_some())
                {
                    item.field_handle = own.or(item.field_handle);
                }
                cell.cell_type = if cell.contents[0].content_type == TableCellContentType::Block {
                    CellType::Block
                } else {
                    CellType::Text
                };
            }
            for (value, from) in cell.contents.iter_mut().zip(&source.contents) {
                let unset = value.format_property_flags == 0
                    && value.format_override_flags == 0
                    && value.format_value_data_type == 0;
                if unset {
                    value.format_property_flags = from.format_property_flags;
                    value.format_override_flags = from.format_override_flags;
                    value.format_value_data_type = from.format_value_data_type;
                    value.format_value_unit_type = from.format_value_unit_type;
                    value.value_format = from.value_format.clone();
                    // The rest of the content's format (text style, height,
                    // color, rotation, alignment) is kept there too.
                    value.text_style_handle = from.text_style_handle;
                    value.text_style_name = from.text_style_name.clone();
                    value.color = from.color;
                    value.rotation = from.rotation;
                    value.scale = from.scale;
                    value.text_height = from.text_height;
                    value.alignment = from.alignment;
                }
            }
            let Some(from) = source.style.as_ref() else {
                continue;
            };
            if cell.style.is_none() {
                cell.style = Some(from.clone());
                continue;
            }
            for property in [P::DATA_TYPE, P::DATA_FORMAT] {
                if !from.sets(property) || cell.style.as_ref().is_some_and(|s| s.sets(property)) {
                    continue;
                }
                let style = cell.style.get_or_insert_with(Default::default);
                if property == P::DATA_TYPE {
                    style.value_data_type = from.value_data_type;
                    style.value_unit_type = from.value_unit_type;
                } else {
                    style.value_format = from.value_format.clone();
                }
                style.property_flags.insert(property);
            }
        }
    }
}

/// Whether the table's roundtrip record is that of a broken table (70 = 1; it is
/// 2 for a whole one): it lists the parts, and the content has the rows of all.
fn is_broken(document: &CadDocument, table: Handle) -> bool {
    let record = roundtrip_record(document, table);
    let Some(Some(ObjectType::XRecord(record))) = record.map(|r| document.objects.get(&r)) else {
        return false;
    };
    table_section(record).is_some_and(|section| {
        record.entries[section]
            .iter()
            .find(|entry| entry.code == 70)
            .is_some_and(|entry| matches!(entry.value, XRecordValue::Int16(1)))
    })
}

/// A cell of the content names a copy of its field, which the content owns and
/// lists: where the table's cell still has a field, the copy stays.
fn keep_own_fields(written: &mut Table, content: &Table, own: impl Fn(Handle) -> bool) {
    let mut kept = Vec::new();
    for (row, before) in written.rows.iter_mut().zip(&content.rows) {
        for (cell, before) in row.cells.iter_mut().zip(&before.cells) {
            for (item, before) in cell.contents.iter_mut().zip(&before.contents) {
                if item.field_handle.is_some() {
                    let copy = before.field_handle.filter(|field| own(*field));
                    item.field_handle = copy.or(item.field_handle);
                    kept.extend(copy);
                }
            }
        }
    }
    written.field_handles = kept;
}

/// The cells of the content that name a field it does not own get a copy.
fn copy_foreign_fields(document: &mut CadDocument, content: Handle, own: impl Fn(Handle) -> bool) {
    let Some(ObjectType::TableContent(object)) = document.objects.get(&content) else {
        return;
    };
    let mut foreign = Vec::new();
    for (r, row) in object.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            for (i, item) in cell.contents.iter().enumerate() {
                if let Some(field) = item.field_handle.filter(|field| !own(*field)) {
                    foreign.push((r, c, i, field));
                }
            }
        }
    }
    for (r, c, i, field) in foreign {
        let Some(copy) = copy_field(document, field, content, 0) else {
            continue;
        };
        if let Some(ObjectType::TableContent(object)) = document.objects.get_mut(&content) {
            object.rows[r].cells[c].contents[i].field_handle = Some(copy);
            object.field_handles.push(copy);
        }
    }
}

/// A copy of a field, with copies of the fields in it, for another owner.
fn copy_field(
    document: &mut CadDocument,
    field: Handle,
    owner: Handle,
    depth: usize,
) -> Option<Handle> {
    // Fields are nested a few deep; a chain of a damaged file may be a circle.
    if depth > 32 {
        return None;
    }
    let Some(ObjectType::Field(from)) = document.objects.get(&field) else {
        return None;
    };
    let mut copy = from.clone();
    let handle = document.allocate_handle();
    (copy.handle, copy.owner) = (handle, owner);
    copy.child_fields = copy
        .child_fields
        .iter()
        .filter_map(|child| copy_field(document, *child, handle, depth + 1))
        .collect();
    document.objects.insert(handle, ObjectType::Field(copy));
    Some(handle)
}

/// Before a DXF write: every table record gets its content object and its
/// geometry object (where each cell's content sits), written from the
/// table as it is now (objects read from a file are brought up to date with
/// edits made since).
pub(crate) fn prepare_table_entity_roundtrip(document: &mut std::borrow::Cow<'_, CadDocument>) {
    let tables = table_handles(document);
    if tables.is_empty() {
        return;
    }
    let document = document.to_mut();
    document.classes.ensure_default("TABLECONTENT");
    document.classes.ensure_default("TABLEGEOMETRY");
    let owners: HashMap<Handle, Handle> = document
        .objects
        .iter()
        .filter_map(|(field, object)| match object {
            ObjectType::Field(object) => Some((*field, object.owner)),
            _ => None,
        })
        .collect();
    for handle in tables {
        let Some(EntityType::Table(table)) = document.get_entity(handle).cloned() else {
            continue;
        };
        let content = match roundtrip_content(document, handle) {
            Some(content) => content,
            None => {
                let record = document.ensure_xrecord(handle, RECORD_KEY);
                let content = document.allocate_handle();
                if let Some(ObjectType::XRecord(xrecord)) = document.objects.get_mut(&record) {
                    // The record may carry other roundtrip data: replace only
                    // this table's section (a stale one, if any).
                    if let Some(section) = table_section(xrecord) {
                        xrecord.entries.drain(section);
                    }
                    xrecord.add_string(102, MARKER);
                    xrecord.add_handle(360, content);
                    xrecord.entries.extend(whole_entries(&table));
                }
                let mut placeholder = Table::default();
                placeholder.common.handle = content;
                placeholder.common.owner_handle = record;
                placeholder.common.reactors = vec![record];
                document
                    .objects
                    .insert(content, ObjectType::TableContent(Box::new(placeholder)));
                content
            }
        };
        store_breaks(document, &table);
        let broken = is_broken(document, handle);
        // Rows drawn by the further tables the record lists, or may list.
        let has_parts = broken
            && (roundtrip_entry(document, handle, 330).is_some()
                || !Breaks::of(&table).is_broken());
        if let Some(ObjectType::TableContent(object)) = document.objects.get_mut(&content) {
            let mut written = table.clone();
            keep_own_fields(&mut written, object, |field| owners.get(&field) == Some(&content));
            if has_parts && object.rows.len() > written.rows.len() {
                // The table is the first part only.
                let others = object.rows.split_off(written.rows.len());
                written.rows.extend(others);
            }
            written.common.handle = object.common.handle;
            written.common.owner_handle = object.common.owner_handle;
            written.common.reactors = object.common.reactors.clone();
            written.common.xdictionary_handle = object.common.xdictionary_handle;
            **object = *written;
        }
        copy_foreign_fields(document, content, |field| {
            owners.get(&field) == Some(&content)
        });
        let geometry = match roundtrip_geometry(document, handle) {
            Some(geometry) => geometry,
            None => {
                let Some(record) = roundtrip_record(document, handle) else {
                    continue;
                };
                let geometry = document.allocate_handle();
                let mut object =
                    DataObject::new(DataObjectData::TableGeometry(TableGeometry::default()));
                object.handle = geometry;
                object.owner = record;
                document
                    .objects
                    .insert(geometry, ObjectType::DataObject(object));
                if let Some(ObjectType::XRecord(xrecord)) = document.objects.get_mut(&record) {
                    if let Some(section) = table_section(xrecord) {
                        if let Some(entry) = xrecord.entries[section.clone()]
                            .iter_mut()
                            .find(|entry| entry.code == 361)
                        {
                            entry.value = XRecordValue::Handle(geometry);
                        } else {
                            xrecord.add_handle(361, geometry);
                            let entry = xrecord.entries.pop().expect("added geometry entry");
                            xrecord.entries.insert(section.end, entry);
                        }
                    }
                }
                geometry
            }
        };
        if let Some(ObjectType::DataObject(object)) = document.objects.get_mut(&geometry) {
            object.data = DataObjectData::TableGeometry(table_geometry(&table));
        }
        // The last 90 of a whole table's record is its last row index.
        if let Some(record) = roundtrip_record(document, handle).filter(|_| !broken) {
            if let Some(ObjectType::XRecord(xrecord)) = document.objects.get_mut(&record) {
                let last_row = table.rows.len().saturating_sub(1) as i32;
                if let Some(section) = table_section(xrecord) {
                    if let Some(entry) = xrecord.entries[section]
                        .iter_mut()
                        .filter(|entry| entry.code == 90)
                        .nth(2)
                    {
                        entry.value = XRecordValue::Int32(last_row);
                    }
                }
            }
        }
    }
}
