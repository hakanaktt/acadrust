//! A DXF file keeps a table's modern content (cell value types, data
//! formats, content formats) outside the ACAD_TABLE record: in a TABLECONTENT
//! object reached through the table's extension dictionary
//! (`ACAD_XREC_ROUNDTRIP` → XRECORD `ACAD_ROUNDTRIP_2008_TABLE_ENTITY` → 360).
//! The table record itself carries only the older cell layout, which has no
//! data type. DWG files keep that content inside the table record.

use crate::document::CadDocument;
use crate::entities::table::{
    BreakFlowDirection, BreakOptionFlags, CellStylePropertyFlags as P, CellType, CellValueType,
    Table, TableCell, TableCellContentType,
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
    record_in(document, document.extension_dictionary_handle(table)?)
}

/// The roundtrip record of extension dictionary `dictionary`.
fn record_in(document: &CadDocument, dictionary: Handle) -> Option<Handle> {
    let Some(ObjectType::Dictionary(entries)) = document.objects.get(&dictionary) else {
        return None;
    };
    let record = entries.get(RECORD_KEY)?;
    matches!(document.objects.get(&record), Some(ObjectType::XRecord(_))).then_some(record)
}

/// The handle a table's roundtrip record keeps under `code` (360 the
/// content object, 361 the geometry object).
fn roundtrip_entry(document: &CadDocument, table: Handle, code: i32) -> Option<Handle> {
    entry_in(document, roundtrip_record(document, table)?, code)
}

/// The handle roundtrip record `record` keeps under `code`.
fn entry_in(document: &CadDocument, record: Handle, code: i32) -> Option<Handle> {
    let Some(ObjectType::XRecord(record)) = document.objects.get(&record) else {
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

/// Before a DXF or R2000 DWG write, after the table styles' cell style maps and the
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

/// The anonymous block a cell shows in place of its items: its only block,
/// beside nothing but the empty text R2007 adds; any other item, a number
/// included, belongs to the cell.
fn stand_in_of(cell: &TableCell, anonymous: impl Fn(Handle) -> bool) -> Option<Handle> {
    let items: Vec<_> = cell.contents.iter().map(plain).collect();
    let only_stand_in = items
        .iter()
        .all(|item| item.block_handle.is_some() || is_empty_value(item));
    let mut blocks = items.iter().filter_map(|item| item.block_handle);
    match (blocks.next(), blocks.next()) {
        (Some(block), None) if only_stand_in && anonymous(block) => Some(block),
        _ => None,
    }
}

/// A table cell of several items as the DWG reader found it: row, column, the
/// stand-in item the entity showed for a cell filled in from the table's
/// content record (`None` for a cell that held its items and agreed with the
/// record), and the items read. Kept in a saved session: changing its shape
/// stops older sessions that hold notes from loading.
pub(crate) type ReadCell = (
    usize,
    usize,
    Option<crate::entities::CellContent>,
    Vec<crate::entities::CellContent>,
);

/// An empty text, as R2007 adds beside a block: not an item of the cell.
fn is_empty_value(item: &crate::entities::CellContent) -> bool {
    item.block_handle.is_none()
        && item.content_type == TableCellContentType::Value
        && item.field_handle.is_none()
        && matches!(
            item.value.value_type,
            CellValueType::Unknown | CellValueType::String
        )
        && item.value.display().is_empty()
}

/// A value with nothing to show: an empty text of no particular type.
fn no_value(value: &crate::entities::CellValue) -> bool {
    matches!(
        value.value_type,
        CellValueType::Unknown | CellValueType::String | CellValueType::General
    ) && value.display().is_empty()
}

/// Whether R2007's writer keeps something of `value` to show: its body,
/// unless flagged 1 (text only for a String or General value, a Date or
/// Handle only with a payload, nothing for an Unknown, Buffer or
/// ResultBuffer one), or its formatted text, unless its unit code is 12.
fn kept_in_r2007(value: &crate::entities::CellValue) -> bool {
    let body = value.flags & 1 == 0
        && match value.type_code() {
            4 | 0x200 => !value.text.is_empty(),
            8 => !value.binary_value.is_empty(),
            0x40 => value.handle_value.is_some_and(|handle| !handle.is_null()),
            1 | 2 | 0x10 | 0x20 => true,
            _ => false,
        };
    let formatted = value.unit_type_code() != 12 && !value.formatted_value.is_empty();
    !no_value(value) && (body || formatted)
}

/// `item` with null block and FIELD handles as none: the writer writes a
/// null handle as 0, which reads back as none.
fn plain(item: &crate::entities::CellContent) -> crate::entities::CellContent {
    crate::entities::CellContent {
        block_handle: item.block_handle.filter(|handle| !handle.is_null()),
        field_handle: item.field_handle.filter(|handle| !handle.is_null()),
        ..item.clone()
    }
}

/// An item with nothing to show, whatever its type.
fn blank(item: &crate::entities::CellContent) -> bool {
    let item = plain(item);
    item.block_handle.is_none() && item.field_handle.is_none() && no_value(&item.value)
}

/// Whether a cell holds one anonymous block beside blank padding of any type:
/// the shape an older save writes, and the next read may take, as a stand-in.
fn lone_anonymous(cell: &TableCell, anonymous: impl Fn(Handle) -> bool) -> bool {
    let mut blocks = cell
        .contents
        .iter()
        .filter_map(|item| plain(item).block_handle);
    let only = cell
        .contents
        .iter()
        .all(|item| plain(item).block_handle.is_some() || blank(item));
    only && matches!((blocks.next(), blocks.next()), (Some(block), None) if anonymous(block))
}

/// How many items of `cell` a DWG of `version` (R13 to R2007) shows, as the
/// legacy writer takes them: the block or FIELD of
/// [`TableCell::legacy_layout`], else the text of the first item; from R2007
/// also the first value (else the first item's). `None` when it writes a
/// block or FIELD that none of the items holds.
fn shown_in_legacy(
    blocks: &std::collections::HashSet<Handle>,
    cell: &TableCell,
    version: crate::types::DxfVersion,
) -> Option<usize> {
    use crate::types::DxfVersion;
    let layout = cell.legacy_layout();
    let pick = cell
        .contents
        .iter()
        .find(|item| item.content_type == TableCellContentType::Value)
        .or_else(|| cell.contents.first())
        // A Block item's value is no item of its own, unless it has no block.
        .filter(|item| {
            item.content_type != TableCellContentType::Block || plain(item).block_handle.is_none()
        });
    let value = pick.is_some_and(|item| kept_in_r2007(&item.value));
    let r2007 = version >= DxfVersion::AC1021;
    // The writer writes a null handle as none.
    let handle = layout.value_handle.filter(|handle| !handle.is_null());
    Some(match (layout.cell_type, handle) {
        (CellType::Block, handle) => {
            // A block the cell kept from an older file but no item holds is stale.
            let own = |handle: Handle| {
                cell.contents
                    .iter()
                    .any(|item| item.block_handle == Some(handle))
            };
            if handle.is_some_and(|handle| !own(handle)) {
                return None;
            }
            let drawn = handle.is_some_and(|handle| blocks.contains(&handle));
            usize::from(drawn) + usize::from(r2007 && value)
        }
        // A FIELD, from R2004, shows when it is one of the items.
        (CellType::Text, Some(handle)) => {
            if !cell
                .contents
                .iter()
                .any(|item| item.field_handle == Some(handle))
            {
                return None;
            }
            usize::from(version >= DxfVersion::AC1018)
        }
        (CellType::Text, None) if r2007 => usize::from(value),
        (CellType::Text, None) => usize::from(
            cell.contents
                .first()
                .is_some_and(|item| !item.value.display().is_empty()),
        ),
    })
}

/// Whether two lists hold the same items. Which FIELD an item holds is not
/// compared, since an entity and its content record each own a copy; whether
/// it holds one is.
fn same_items(a: &[crate::entities::CellContent], b: &[crate::entities::CellContent]) -> bool {
    let unowned = |item: &crate::entities::CellContent| {
        let item = plain(item);
        crate::entities::CellContent {
            field_handle: item.field_handle.map(|_| Handle::default()),
            ..item
        }
    };
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| unowned(a) == unowned(b))
}

/// Each table with the content record its roundtrip record names, for a pass
/// over every table: the dictionaries are found in one walk over the objects
/// and each roundtrip record is read once, however many tables name it.
fn content_records(document: &CadDocument) -> Vec<(Handle, Option<Handle>)> {
    let owned = document.owned_dictionaries();
    let mut targets = HashMap::new();
    table_handles(document)
        .into_iter()
        .map(|table| {
            let record = document
                .extension_dictionary_handle_in(table, &owned)
                .and_then(|dictionary| record_in(document, dictionary));
            let target = record.and_then(|record| {
                *targets
                    .entry(record)
                    .or_insert_with(|| entry_in(document, record, 360))
            });
            (table, target)
        })
        .collect()
}

/// The tables that name each content record. AutoCAD gives each table its
/// own; a shared one (a copy that keeps the original's extension dictionary, or
/// a crafted file) lists no table's own items, so it neither fills in a table
/// nor takes a table's items, and [`validate_dwg_mixed_cells`] refuses a DWG
/// save while it lists a cell of several items.
fn sharers(records: &[(Handle, Option<Handle>)]) -> HashMap<Handle, Vec<Handle>> {
    let mut sharers: HashMap<Handle, Vec<Handle>> = HashMap::new();
    for (table, target) in records {
        if let Some(target) = target {
            sharers.entry(*target).or_default().push(*table);
        }
    }
    sharers
}

/// Whether more than one table names content record `target`.
fn is_shared(sharers: &HashMap<Handle, Vec<Handle>>, target: Option<Handle>) -> bool {
    target.is_some_and(|target| sharers.get(&target).is_some_and(|tables| tables.len() > 1))
}

/// Whether a content record lists a cell of several items.
fn lists_several(content: &Table) -> bool {
    content
        .rows
        .iter()
        .flat_map(|row| &row.cells)
        .any(|cell| cell.contents.len() > 1)
}

/// The drawing's anonymous blocks, looked up once per pass.
fn anonymous_blocks(document: &CadDocument) -> std::collections::HashSet<Handle> {
    document
        .block_records
        .iter()
        .filter(|record| record.is_anonymous())
        .map(|record| record.handle)
        .collect()
}

/// A table's noted cells by row and column.
fn noted_cells(document: &CadDocument, table: Handle) -> HashMap<(usize, usize), &ReadCell> {
    document
        .dwg_mixed_cells
        .get(&table)
        .into_iter()
        .flatten()
        .map(|cell| ((cell.0, cell.1), cell))
        .collect()
}

/// The stand-in a cell was read with, while it still draws the cell: the
/// cell holds exactly the items read, FIELDs included, and its anonymous
/// block is still there.
fn stand_in_still_shows<'a>(
    anonymous: &std::collections::HashSet<Handle>,
    cell: &TableCell,
    noted: Option<&'a ReadCell>,
) -> Option<&'a crate::entities::CellContent> {
    let (_, _, stand_in, items) = noted?;
    let stand_in = stand_in.as_ref()?;
    (cell.contents.len() > 1
        && cell.contents.iter().map(plain).eq(items.iter().map(plain))
        && stand_in
            .block_handle
            .is_some_and(|block| anonymous.contains(&block)))
    .then_some(stand_in)
}

/// A DWG table entity shows a cell with several items as one anonymous
/// stand-in block; the items are in the table's TABLECONTENT record. Put them
/// back in those cells only, leave the rest of the entity as it is, and note
/// the cells in [`CadDocument::dwg_mixed_cells`] for the next DWG save. A
/// record another table also names fills in no cell: the table is noted
/// without items at the record's first cell of several items, so
/// [`validate_dwg_mixed_cells`] refuses every DWG save of the table, even once
/// the record is no longer shared.
pub(crate) fn restore_dwg_mixed_cells(document: &mut CadDocument) {
    let records = content_records(document);
    let sharers = sharers(&records);
    let anonymous = anonymous_blocks(document);
    let mut first_several = HashMap::new();
    for (handle, target) in records {
        let own = !is_shared(&sharers, target);
        let Some(ObjectType::TableContent(content)) =
            target.and_then(|target| document.objects.get(&target))
        else {
            continue;
        };
        if !own {
            // Fills in no cell; the table is marked at the record's first
            // cell of several items, found once per record, so every save is
            // refused.
            let first = *first_several.entry(target).or_insert_with(|| {
                content.rows.iter().enumerate().find_map(|(r, row)| {
                    let c = row.cells.iter().position(|cell| cell.contents.len() > 1);
                    c.map(|c| (r, c))
                })
            });
            if let Some((r, c)) = first {
                let marked = vec![(r, c, None, Vec::new())];
                document.dwg_mixed_cells.insert(handle, marked);
            }
            continue;
        }
        let Some(EntityType::Table(table)) = document.get_entity(handle) else {
            continue;
        };
        if !same_shape(table, content) {
            continue;
        }
        let mut restored = Vec::new();
        let mut agreeing = Vec::new();
        for (r, (row, source_row)) in table.rows.iter().zip(&content.rows).enumerate() {
            for (c, (cell, source)) in row.cells.iter().zip(&source_row.cells).enumerate() {
                if source.contents.len() < 2 {
                    continue;
                }
                let stand_in =
                    stand_in_of(cell, |block| anonymous.contains(&block)).and_then(|stand_in| {
                        cell.contents
                            .iter()
                            .find(|item| item.block_handle == Some(stand_in))
                    });
                if stand_in.is_some() {
                    restored.push((r, c, stand_in.cloned(), source.contents.clone()));
                } else if same_items(&cell.contents, &source.contents) {
                    // Saved by acadrust as R2010+: a later edit takes its record along.
                    agreeing.push((r, c, None, cell.contents.clone()));
                }
            }
        }
        if restored.is_empty() {
            if !agreeing.is_empty() {
                document.dwg_mixed_cells.insert(handle, agreeing);
            }
            continue;
        }
        // The read bytes still say what the file says (stand-in plus record), so
        // an unedited table keeps them; any later edit drops them as usual.
        let raw = table.common.raw_record.clone();
        let Some(EntityType::Table(table)) = document.get_entity_mut(handle) else {
            continue;
        };
        table.common.raw_record = raw;
        let mut cells = agreeing;
        for (r, c, stand_in, contents) in restored {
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
            // Below R2010 the reader names the stand-in here; a text cell's is its
            // FIELD, and a block cell's is its first block.
            cell.value_handle = None;
            cells.push((r, c, stand_in, contents.clone()));
            cell.contents = contents;
        }
        document.dwg_mixed_cells.insert(handle, cells);
    }
}

/// Before a DWG save, for a cell whose content record lists several items.
/// A cell [`restore_dwg_mixed_cells`] filled in shows its stand-in again, as
/// in AutoCAD's own files, so the next read fills it in from the record; once
/// edited, it is written with its items and its record takes them, as does
/// that of a cell read with its items ([`validate_dwg_mixed_cells`] refuses a
/// save older than R2010 that cannot show them, and any save of a record
/// shared now or when read).
pub(crate) fn prepare_dwg_mixed_cells(document: &mut std::borrow::Cow<'_, CadDocument>) {
    // R2010 and later write a cell's items; older versions only its first block.
    let older = document.version < crate::types::DxfVersion::AC1024;
    let records = content_records(document);
    let sharers = sharers(&records);
    let anonymous_blocks = anonymous_blocks(document);
    for (handle, target) in records {
        let Some(EntityType::Table(table)) = document.get_entity(handle) else {
            continue;
        };
        let target = target.filter(|_| !is_shared(&sharers, target));
        let content = match target.and_then(|target| document.objects.get(&target)) {
            Some(ObjectType::TableContent(content)) if same_shape(table, content) => content,
            _ => {
                // Read bytes that show a stand-in need the record that lists its
                // items: without it the entity is written from the cells.
                if document.dwg_mixed_cells.contains_key(&handle)
                    && table.common.raw_record.is_some()
                {
                    // Taking the entity mutably drops its read bytes.
                    document.to_mut().get_entity_mut(handle);
                }
                continue;
            }
        };
        let Some(target) = target else {
            continue;
        };
        let anonymous = |block: Handle| anonymous_blocks.contains(&block);
        let read = noted_cells(document, handle);
        // (row, column, stand-in to show, items the record takes)
        let mut cells = Vec::new();
        for (r, (row, source_row)) in table.rows.iter().zip(&content.rows).enumerate() {
            for (c, (cell, source)) in row.cells.iter().zip(&source_row.cells).enumerate() {
                let noted = read.get(&(r, c)).copied();
                // A noted cell, even with its record cut down since the read.
                if source.contents.len() < 2 && noted.is_none() {
                    continue;
                }
                let differs = !same_items(&cell.contents, &source.contents);
                // The stand-in draws the items read: shown again while they stay.
                let show = stand_in_still_shows(&anonymous_blocks, cell, noted).cloned();
                // Read bytes that show a stand-in no longer valid are not kept.
                let lost = show.is_none() && noted.is_some_and(|noted| noted.2.is_some());
                // Saved older, a lone anonymous block beside padding of any
                // type is written as a stand-in too. One from DXF is AutoCAD's
                // own; any other is an edit. Un-noted from DWG, one is refused
                // before this.
                let sync = differs
                    && (noted.is_some()
                        || older
                            && stand_in_of(cell, anonymous).is_none()
                            && lone_anonymous(cell, anonymous));
                if sync || show.is_some() || lost {
                    cells.push((r, c, show, sync.then(|| cell.contents.clone())));
                }
            }
        }
        if cells.is_empty() {
            continue;
        }
        // The read bytes stay valid only while every such cell shows its
        // stand-in again over an unchanged record.
        let keep_raw = cells
            .iter()
            .all(|(_, _, show, record)| show.is_some() && record.is_none());
        let raw = table.common.raw_record.clone();
        let document = document.to_mut();
        if let Some(ObjectType::TableContent(content)) = document.objects.get_mut(&target) {
            for (r, c, _, record) in &mut cells {
                if let Some(record) = record.take() {
                    content.rows[*r].cells[*c].contents = record;
                }
            }
        }
        // On the copy being written: bytes read with the record as it was
        // stay valid as the table shows its stand-ins again; otherwise the
        // entity is written from what it holds.
        let Some(EntityType::Table(table)) = document.get_entity_mut(handle) else {
            continue;
        };
        if keep_raw {
            table.common.raw_record = raw;
        }
        for (r, c, show, _) in cells {
            let cell = &mut table.rows[r].cells[c];
            if let Some(stand_in) = show {
                cell.cell_type = CellType::Block;
                cell.contents = vec![stand_in];
            } else if cell.contents.is_empty() {
                // An emptied block cell has no block.
                cell.cell_type = CellType::Text;
            }
        }
    }
}

/// A DWG of R13 to R2007 holds one block in a cell, and from R2007 one value
/// beside it: AutoCAD shows a cell of more items there as an anonymous block
/// that draws them, which acadrust does not draw. Refuses such a save when a
/// table cell would show fewer items than it holds, unless it shows again,
/// over a fitting content record, the stand-in it was read with.
///
/// In every version, also refuses a save of a table whose content record of
/// several items another table names, or did when read: the record lists one
/// table's items at most, so writing it loses or mixes them. A cell of a
/// drawing read from DWG that shows a stand-in over a record of several items
/// without having been noted is taken for such a table, since the reader notes
/// every one (only a session saved before notes were kept lacks them).
pub(crate) fn validate_dwg_mixed_cells(document: &CadDocument) -> crate::error::Result<()> {
    use crate::types::DxfVersion;
    let version = document.version;
    // R12 is written by its own writer, without ACAD_TABLE.
    if version < DxfVersion::AC1012 {
        return Ok(());
    }
    // R2010 and later write every item of a cell.
    let legacy = version < DxfVersion::AC1024;
    let from_dwg = document.dwg_source_version.is_some();
    // Read from a DWG older than R2010, whose cells hold one block: a lone
    // anonymous block there is a stand-in, whatever its padding.
    let from_legacy = document
        .dwg_source_version
        .is_some_and(|source| source < DxfVersion::AC1024);
    let refuse = |message: String| {
        Err(crate::error::DxfError::NotImplemented(format!(
            "{message}; acadrust cannot tell whose items the record lists, so a DWG save \
             could lose or mix them"
        )))
    };
    let records = content_records(document);
    let sharers = sharers(&records);
    let mut several_items = HashMap::new();
    let anonymous = anonymous_blocks(document);
    let blocks: std::collections::HashSet<Handle> =
        document.block_records.iter().map(|b| b.handle).collect();
    for (handle, target) in records {
        let Some(EntityType::Table(table)) = document.get_entity(handle) else {
            continue;
        };
        let content = match target.and_then(|target| document.objects.get(&target)) {
            Some(ObjectType::TableContent(content)) => Some(content),
            _ => None,
        };
        let sharing = is_shared(&sharers, target);
        if sharing
            && *several_items
                .entry(target)
                .or_insert_with(|| content.is_some_and(|content| lists_several(content)))
        {
            let other = target
                .and_then(|target| sharers[&target].iter().find(|t| **t != handle).copied())
                .unwrap_or_default();
            return refuse(format!(
                "Table {handle}: its content record, which lists cells of several items, is \
                 shared with table {other}"
            ));
        }
        let mut notes = document.dwg_mixed_cells.get(&handle).into_iter().flatten();
        if let Some((r, c, _, _)) = notes.find(|cell| cell.3.is_empty()) {
            return refuse(format!(
                "Table {handle}: its content record, which lists several items for row {r}, \
                 column {c}, was shared with another table when read"
            ));
        }
        let fitting = content.filter(|content| !sharing && same_shape(table, content));
        let read = noted_cells(document, handle);
        for (r, row) in table.rows.iter().enumerate() {
            for (c, cell) in row.cells.iter().enumerate() {
                let noted = read.get(&(r, c)).copied();
                // Its stand-in, shown again, draws the items read; without a
                // fitting record it is not shown again.
                if fitting.is_some() && stand_in_still_shows(&anonymous, cell, noted).is_some() {
                    continue;
                }
                let source = fitting.map(|content| &content.rows[r].cells[c].contents);
                let several = source.is_some_and(|source| source.len() > 1);
                let shown = |block: Handle| anonymous.contains(&block);
                if from_dwg
                    && noted.is_none()
                    && several
                    && source.is_some_and(|source| !same_items(&cell.contents, source))
                    && (stand_in_of(cell, shown).is_some()
                        || from_legacy && lone_anonymous(cell, shown))
                {
                    return refuse(format!(
                        "Table {handle}, row {r}, column {c}: the cell shows one anonymous \
                         block over a content record of several items but was not noted when \
                         read (its record was shared with another table then and the session \
                         was saved without its notes, the block's padding is of a type the \
                         reader does not take for a stand-in's, or the cell was set to an \
                         anonymous block since)"
                    ));
                }
                if !legacy {
                    continue;
                }
                // A cell of one item is written as it always was.
                if cell.contents.len() < 2 {
                    continue;
                }
                let items = cell.contents.iter().filter(|item| !blank(item)).count();
                let reason = match shown_in_legacy(&blocks, cell, version) {
                    None => "keeps an old block or FIELD none of its items holds".to_string(),
                    Some(shown) if items > shown => {
                        format!("of {items} items shows only {shown}")
                    }
                    Some(_) => continue,
                };
                let shared = if sharing {
                    " (its content record is shared with another table)"
                } else {
                    ""
                };
                return Err(crate::error::DxfError::NotImplemented(format!(
                    "Table {handle}, row {r}, column {c}: a cell {reason}{shared} in DWG \
                     {version:?}, which keeps no current drawing of its items; save as DWG \
                     R2010 or later"
                )));
            }
        }
    }
    Ok(())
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
            cell.geometry_handle = source.geometry_handle.or(cell.geometry_handle);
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

/// Before a DXF or R2000 DWG write: every table record gets its content object and its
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::CellContent;
    use crate::tables::BlockRecord;
    use crate::types::DxfVersion;
    use crate::{DwgReader, DwgWriter, DxfReader, DxfWriter};
    use std::borrow::Cow;
    use std::io::Cursor;

    fn add_block(doc: &mut CadDocument, name: &str) -> Handle {
        let mut block = BlockRecord::new(name);
        block.handle = doc.allocate_handle();
        block.block_entity_handle = doc.allocate_handle();
        block.block_end_handle = doc.allocate_handle();
        let handle = block.handle;
        doc.block_records.add(block).unwrap();
        handle
    }

    fn table_of(doc: &CadDocument) -> &Table {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Table(t) => Some(t.as_ref()),
                _ => None,
            })
            .unwrap()
    }

    /// A table whose first cell lists two symbols and a label, read from a
    /// DWG of `version` that shows the cell as a stand-in, as AutoCAD does.
    fn opened(version: DxfVersion) -> CadDocument {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let symbol = add_block(&mut doc, "symbol");
        let mut table = Table::new(Vector3::ZERO, 1, 2);
        table.rows[0].cells[0] = TableCell::block(symbol);
        table.rows[0].cells[0]
            .contents
            .extend([CellContent::block(symbol), CellContent::text("FD60")]);
        doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
        let dxf = DxfWriter::new(&doc).write_to_vec().unwrap();
        let mut doc = DxfReader::from_reader(Cursor::new(dxf))
            .unwrap()
            .read()
            .unwrap();
        let stand_in = add_block(&mut doc, "*U90");
        let handle = table_of(&doc).common.handle;
        if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
            t.rows[0].cells[0] = TableCell::block(stand_in);
            let item = &mut t.rows[0].cells[0].contents[0];
            (item.scale, item.rotation) = (2.0, 0.5);
            item.format_property_flags = (P::BLOCK_SCALE | P::ROTATION).bits() as i32;
        }
        doc.version = version;
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
    }

    /// The first cell's items as written: block names and texts.
    fn written(doc: &CadDocument) -> Vec<String> {
        let mut prepared = Cow::Borrowed(doc);
        prepare_dwg_mixed_cells(&mut prepared);
        table_of(&prepared).rows[0].cells[0]
            .contents
            .iter()
            .map(|item| match item.block_handle {
                Some(block) => prepared
                    .block_records
                    .iter()
                    .find(|record| record.handle == block)
                    .map_or(String::new(), |record| record.name.clone()),
                None => item.value.text.clone(),
            })
            .collect()
    }

    /// Saved as R2010+, an unedited mixed cell is written as AutoCAD wrote it,
    /// its stand-in; an edited one with its items, which R2010+ holds.
    #[test]
    fn r2010_saves_write_edited_mixed_cells_with_their_items() {
        for version in [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
            let mut doc = opened(version);
            assert_eq!(written(&doc), ["*U90"], "{version:?} unedited");
            let handle = table_of(&doc).common.handle;
            if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
                t.rows[0].cells[0].contents[2] = CellContent::text("FD90");
            }
            assert_eq!(
                written(&doc),
                ["symbol", "symbol", "FD90"],
                "{version:?} edited"
            );
        }
    }

    /// Edited and saved as R2010+, the entity itself holds the items: read
    /// again, the cell is noted with no stand-in, the items in place.
    #[test]
    fn an_edited_r2010_save_writes_the_items_not_the_stand_in() {
        for version in [DxfVersion::AC1015, DxfVersion::AC1021, DxfVersion::AC1032] {
            let mut doc = opened(version);
            let handle = table_of(&doc).common.handle;
            if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
                t.rows[0].cells[0].contents[2] = CellContent::text("FD90");
            }
            for up in [DxfVersion::AC1024, DxfVersion::AC1032] {
                let mut copy = doc.clone();
                copy.version = up;
                let bytes = DwgWriter::write_to_vec(&copy).unwrap();
                let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
                let noted = read.dwg_mixed_cells.get(&handle).and_then(|cells| {
                    cells
                        .iter()
                        .find(|cell| (cell.0, cell.1) == (0, 0))
                        .cloned()
                });
                let noted = noted.map(|cell| (cell.2.is_none(), cell.3.len()));
                assert_eq!(noted, Some((true, 3)), "{version:?} to {up:?}");
            }
        }
    }

    /// The stand-in shown again keeps the scale and rotation it was read with,
    /// also when an edit elsewhere has the table written from the model.
    #[test]
    fn a_shown_stand_in_keeps_its_placement() {
        for version in [
            DxfVersion::AC1015,
            DxfVersion::AC1018,
            DxfVersion::AC1021,
            DxfVersion::AC1024,
            DxfVersion::AC1032,
        ] {
            let mut doc = opened(version);
            let handle = table_of(&doc).common.handle;
            if let Some(EntityType::Table(t)) = doc.get_entity_mut(handle) {
                t.rows[0].height += 1.0;
            }
            let mut prepared = Cow::Borrowed(&doc);
            prepare_dwg_mixed_cells(&mut prepared);
            let cell = table_of(&prepared).rows[0].cells[0]
                .legacy_layout()
                .into_owned();
            let placement = if version < DxfVersion::AC1024 {
                (cell.block_scale, cell.rotation)
            } else {
                (cell.contents[0].scale, cell.contents[0].rotation)
            };
            assert_eq!(placement, (2.0, 0.5), "{version:?}");
        }
    }

    const SOURCES: [DxfVersion; 6] = [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ];

    const EVERY: [DxfVersion; 7] = [
        DxfVersion::AC1012,
        DxfVersion::AC1014,
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1032,
    ];

    /// `opened(version)` as read from a file (acadrust writes none) in which a
    /// copy of the table, keeping its extension dictionary, shares its content
    /// record: both show the stand-in when the reader runs. Returns the
    /// drawing, the original's handle and the copy's.
    fn read_shared(version: DxfVersion) -> (CadDocument, Handle, Handle) {
        let mut doc = opened(version);
        let original = table_of(&doc).common.handle;
        let stand_in = doc.dwg_mixed_cells[&original][0].2.clone().unwrap();
        if let Some(EntityType::Table(t)) = doc.get_entity_mut(original) {
            t.rows[0].cells[0] = TableCell::block(stand_in.block_handle.unwrap());
            t.rows[0].cells[0].contents = vec![stand_in];
        }
        let mut copy = table_of(&doc).clone();
        copy.common.handle = Handle::NULL;
        let copy = doc.add_entity(EntityType::Table(Box::new(copy))).unwrap();
        doc.dwg_mixed_cells.clear();
        restore_dwg_mixed_cells(&mut doc);
        (doc, original, copy)
    }

    /// The first cell of table `handle`: block names and texts.
    fn cell_of(doc: &CadDocument, handle: Handle) -> Vec<String> {
        let Some(EntityType::Table(t)) = doc.get_entity(handle) else {
            return vec!["no table".into()];
        };
        t.rows[0].cells[0]
            .contents
            .iter()
            .map(|item| match item.block_handle {
                Some(block) => doc
                    .block_records
                    .iter()
                    .find(|record| record.handle == block)
                    .map_or(String::new(), |record| record.name.clone()),
                None => item.value.text.clone(),
            })
            .collect()
    }

    /// A record two tables name fills in neither when read, so its items are
    /// not copied into each; both are noted as read over a shared record.
    #[test]
    fn a_record_shared_when_read_fills_in_no_table() {
        for version in SOURCES {
            let (doc, original, copy) = read_shared(version);
            for table in [original, copy] {
                assert_eq!(cell_of(&doc, table), ["*U90"], "{version:?}");
                let notes = doc.dwg_mixed_cells.get(&table);
                assert!(
                    notes.is_some_and(
                        |notes| !notes.is_empty() && notes.iter().all(|cell| cell.3.is_empty())
                    ),
                    "{version:?}: {notes:?}"
                );
            }
        }
    }

    /// Each table read over a shared record is noted once, at the record's
    /// first cell of several items, however many it lists: the notes grow
    /// with the tables, not with tables times cells.
    #[test]
    fn a_shared_record_is_noted_once_per_table() {
        for version in SOURCES {
            let mut doc = opened(version);
            let original = table_of(&doc).common.handle;
            let target = content_records(&doc)
                .into_iter()
                .find(|(table, _)| *table == original)
                .and_then(|(_, target)| target)
                .unwrap();
            if let Some(ObjectType::TableContent(content)) = doc.objects.get_mut(&target) {
                content.rows[0].cells[1].contents = content.rows[0].cells[0].contents.clone();
            }
            let mut copies = Vec::new();
            for _ in 0..3 {
                let mut copy = table_of(&doc).clone();
                copy.common.handle = Handle::NULL;
                copies.push(doc.add_entity(EntityType::Table(Box::new(copy))).unwrap());
            }
            doc.dwg_mixed_cells.clear();
            restore_dwg_mixed_cells(&mut doc);
            for table in copies.into_iter().chain([original]) {
                let notes = doc.dwg_mixed_cells.get(&table);
                assert_eq!(notes, Some(&vec![(0, 0, None, Vec::new())]), "{version:?}");
            }
        }
    }

    /// `doc` through a session save and load (serde); without serde, as it is.
    fn reloaded(doc: &CadDocument) -> CadDocument {
        #[cfg(feature = "serde")]
        return serde_json::from_str(&serde_json::to_string(doc).unwrap()).unwrap();
        #[cfg(not(feature = "serde"))]
        doc.clone()
    }

    /// Every DWG save of `doc` is refused, naming `table` and the sharing.
    fn refused_everywhere(doc: &CadDocument, table: Handle, case: &str) {
        for to in EVERY {
            let mut d = doc.clone();
            d.version = to;
            let message = DwgWriter::write_to_vec(&d).err().map(|e| e.to_string());
            let names = message.as_ref().is_some_and(|message| {
                message.contains(&format!("Table {table}")) && message.contains("shared")
            });
            assert!(names, "{case} to {to:?}: {message:?}");
        }
    }

    /// A table read over a shared record is refused every DWG save, which
    /// names it and the sharing, while the copy is there.
    #[test]
    fn a_table_read_over_a_shared_record_is_refused_every_save() {
        for version in SOURCES {
            let (doc, original, _) = read_shared(version);
            refused_everywhere(&doc, original, &format!("{version:?}"));
        }
    }

    /// The sharing is remembered whichever table is deleted, before or after
    /// a session reload, with the other left as read or edited into text, a
    /// named block or another anonymous block, and for a save tried again
    /// after a refusal or after another reload.
    #[test]
    fn sharing_when_read_survives_deletion_edits_and_reloads() {
        for version in SOURCES {
            let (mut doc, original, copy) = read_shared(version);
            let named = add_block(&mut doc, "named");
            let other = add_block(&mut doc, "*U91");
            let edits = [
                ("as read", vec![]),
                ("text", vec![CellContent::text("Edited")]),
                ("named block", vec![CellContent::block(named)]),
                ("anonymous block", vec![CellContent::block(other)]),
            ];
            for (gone, kept) in [(copy, original), (original, copy)] {
                for reload_first in [false, true] {
                    for (edit, contents) in &edits {
                        let mut d = if reload_first {
                            reloaded(&doc)
                        } else {
                            doc.clone()
                        };
                        d.remove_entity(gone);
                        if !reload_first {
                            d = reloaded(&d);
                        }
                        if !contents.is_empty() {
                            if let Some(EntityType::Table(t)) = d.get_entity_mut(kept) {
                                t.rows[0].cells[0].contents = contents.clone();
                            }
                        }
                        let case = format!(
                            "{version:?}, {} deleted, reload first {reload_first}, {edit}",
                            if gone == copy { "copy" } else { "original" }
                        );
                        refused_everywhere(&d, kept, &case);
                        refused_everywhere(&d, kept, &format!("{case}, tried again"));
                        refused_everywhere(&reloaded(&d), kept, &format!("{case}, reloaded again"));
                    }
                }
            }
        }
    }

    /// A session saved before the notes were kept loads without them. A
    /// stand-in over a record of several items is still refused; a cell
    /// edited away from it cannot be told from an ordinary edit, so its
    /// sharing is lost: such a save goes through.
    #[cfg(feature = "serde")]
    #[test]
    fn an_older_session_without_the_notes_loads() {
        for version in SOURCES {
            let (mut doc, original, copy) = read_shared(version);
            doc.remove_entity(copy);
            let mut json = serde_json::to_value(&doc).unwrap();
            let fields = json.as_object_mut().unwrap();
            assert!(fields.remove("dwg_mixed_cells").is_some(), "{version:?}");
            let mut older: CadDocument = serde_json::from_value(json).unwrap();
            assert!(older.dwg_mixed_cells.is_empty(), "{version:?}");
            refused_everywhere(&older, original, &format!("{version:?} older"));
            if let Some(EntityType::Table(t)) = older.get_entity_mut(original) {
                t.rows[0].cells[0].contents = vec![CellContent::text("Edited")];
            }
            older.version = DxfVersion::AC1032;
            assert!(DwgWriter::write_to_vec(&older).is_ok(), "{version:?}");
        }
    }

    /// Read from a DWG older than R2010, a stand-in beside empty padding of
    /// the General type, which the R2007 reader gives a type code 0x200 value,
    /// is not filled in; its record is not overwritten either: every save is
    /// refused, also over a record shared when read, after a reload and the
    /// copy's deletion.
    #[test]
    fn a_stand_in_beside_general_padding_is_refused() {
        let padded = |doc: &mut CadDocument, table: Handle| {
            let stand_in = doc.dwg_mixed_cells[&table][0].2.clone().unwrap();
            let mut padding = CellContent::text("");
            padding.value.value_type = CellValueType::General;
            if let Some(EntityType::Table(t)) = doc.get_entity_mut(table) {
                t.rows[0].cells[0] = TableCell::block(stand_in.block_handle.unwrap());
                t.rows[0].cells[0].contents = vec![stand_in, padding];
            }
        };
        for version in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1021] {
            let mut doc = opened(version);
            let original = table_of(&doc).common.handle;
            padded(&mut doc, original);
            let mut own = doc.clone();
            own.dwg_mixed_cells.clear();
            restore_dwg_mixed_cells(&mut own);
            for to in EVERY {
                own.version = to;
                let message = DwgWriter::write_to_vec(&own).err().map(|e| e.to_string());
                let names = message.as_ref().is_some_and(|message| {
                    message.contains(&format!("Table {original}, row 0, column 0"))
                });
                assert!(names, "{version:?} own to {to:?}: {message:?}");
            }
            let mut copy = table_of(&doc).clone();
            copy.common.handle = Handle::NULL;
            let copy = doc.add_entity(EntityType::Table(Box::new(copy))).unwrap();
            doc.dwg_mixed_cells.clear();
            restore_dwg_mixed_cells(&mut doc);
            // As a session saved before the notes were kept.
            doc.dwg_mixed_cells.clear();
            doc.remove_entity(copy);
            for to in EVERY {
                let mut d = doc.clone();
                d.version = to;
                let message = DwgWriter::write_to_vec(&d).err().map(|e| e.to_string());
                let names = message.as_ref().is_some_and(|message| {
                    message.contains(&format!("Table {original}")) && message.contains("shared")
                });
                assert!(names, "{version:?} to {to:?}: {message:?}");
            }
        }
    }

    /// A table of other dimensions over a record shared when read is refused
    /// too, also once the table that fits the record is deleted, before or
    /// after a session reload, and edited.
    #[test]
    fn a_table_of_other_dimensions_read_over_a_shared_record_is_refused() {
        for version in SOURCES {
            let mut doc = opened(version);
            let original = table_of(&doc).common.handle;
            let mut copy = table_of(&doc).clone();
            copy.common.handle = Handle::NULL;
            let row = copy.rows[0].clone();
            copy.rows.push(row);
            let copy = doc.add_entity(EntityType::Table(Box::new(copy))).unwrap();
            doc.dwg_mixed_cells.clear();
            restore_dwg_mixed_cells(&mut doc);
            let mut before = reloaded(&doc);
            before.remove_entity(original);
            let mut after = doc.clone();
            after.remove_entity(original);
            let mut edited = reloaded(&after);
            if let Some(EntityType::Table(t)) = edited.get_entity_mut(copy) {
                t.rows[0].cells[0].contents = vec![CellContent::text("Edited")];
            }
            for (case, d) in [
                ("deleted", &after),
                ("reloaded, then deleted", &before),
                ("deleted, reloaded, edited", &edited),
            ] {
                refused_everywhere(d, copy, &format!("{version:?} {case}"));
            }
        }
    }

    /// Control: a session reload of a table with a record of its own keeps
    /// its note, and an R2010+ save writes the items it holds.
    #[cfg(feature = "serde")]
    #[test]
    fn a_reloaded_table_with_its_own_record_saves_as_r2010() {
        for version in SOURCES {
            let doc = opened(version);
            let handle = table_of(&doc).common.handle;
            let mut reloaded: CadDocument =
                serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
            for to in [DxfVersion::AC1024, DxfVersion::AC1032] {
                reloaded.version = to;
                let bytes = DwgWriter::write_to_vec(&reloaded).unwrap();
                let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
                assert_eq!(
                    cell_of(&read, handle),
                    ["symbol", "symbol", "FD60"],
                    "{version:?} to {to:?}"
                );
            }
        }
    }
}
