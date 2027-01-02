//! Top-level DWG file writer
//!
//! Orchestrates all section writers to produce a complete DWG binary file.
//! Supports three file formats:
//!
//! - **AC15** (R13/R14/R2000): Linear format with sequential sections
//! - **AC18** (R2004/R2010+): Page-based format with LZ77 compression
//! - **AC21** (R2007): RS-encoded pages with LZ77 AC21 compression and CRC-64
//!
//! ## Usage
//!
//! ```no_run
//! use acadrust::document::CadDocument;
//! use acadrust::io::dwg::DwgWriter;
//!
//! let doc = CadDocument::new();
//! DwgWriter::write_to_file("output.dwg", &doc).unwrap();
//! ```
//!
//! Based on the reference `DwgWriter` class.

use std::fs::File;
use std::io::{BufWriter, Cursor, Seek, Write};
use std::path::Path;

use crate::document::{CadDocument, HeaderVariables, SummaryInfo};
use crate::error::{DxfError, Result};
use crate::types::{DxfVersion, Handle};

use super::dwg_stream_writers::{
    app_info_writer, aux_header_writer, classes_writer, handle_writer, header_writer,
    DwgObjectWriter,
};
use super::file_headers::{
    section_names, DwgFileHeaderWriterAC15, DwgFileHeaderWriterAC18, DwgFileHeaderWriterAC21,
};
use super::size_limits::MAX_DATA_PAGE_SIZE;

// ════════════════════════════════════════════════════════════════════════════
//  Public API
// ════════════════════════════════════════════════════════════════════════════

/// DWG binary file writer.
///
/// Produces a complete DWG file from a [`CadDocument`].
/// The output version is determined by [`CadDocument::version`].
pub struct DwgWriter;

impl DwgWriter {
    /// Write a DWG file to the given path.
    ///
    /// # Errors
    /// Returns an error if:
    /// - The version is `Unknown`
    /// - An I/O error occurs
    /// - The document contains invalid data
    pub fn write_to_file<P: AsRef<Path>>(path: P, document: &CadDocument) -> Result<()> {
        validate_unknown_records(document)?;
        crate::objects::validate_dwg_mixed_cells(document)?;
        let file = File::create(path)?;
        let writer = BufWriter::new(file);
        Self::write_to_writer(writer, document)
    }

    /// Write a DWG file to any `Write + Seek` output.
    pub fn write_to_writer<W: Write + Seek>(mut output: W, document: &CadDocument) -> Result<()> {
        validate_unknown_records(document)?;
        crate::objects::validate_dwg_mixed_cells(document)?;
        if document.version == DxfVersion::AC1009 {
            let bytes = crate::io::dwg::r12::write_document(document)?;
            output.write_all(&bytes)?;
            return Ok(());
        }
        let mut prepared = crate::io::loft_parameters::prepared(document);
        prepare_multiline_attributes(&mut prepared);
        prepare_surface_classes(&mut prepared);
        prepare_map_image_class(&mut prepared);
        prepare_unique_parts(&mut prepared);
        prepare_references(
            &mut prepared,
            document.dwg_source_version == Some(document.version),
        );
        prepare_xdata_apps(&mut prepared);
        prepare_table_keys(&mut prepared);
        prepare_active_viewport_elevation(&mut prepared);
        prepare_overall_viewports(&mut prepared);
        prepare_roundtrip_records(&mut prepared);
        crate::objects::prepare_dwg_mixed_cells(&mut prepared);
        solid_history::fold(&mut prepared);
        prepare_plot_style_name_dictionary(&mut prepared);
        // R2010+ style records own their starting table; older ones keep it
        // in the extension dictionary.
        let in_dictionary = prepared.version < DxfVersion::AC1024;
        crate::objects::prepare_table_style_templates(&mut prepared, in_dictionary);
        prepare_book_colors(&mut prepared)?;
        let document = prepared.as_ref();
        let perf = std::env::var_os("PERF").is_some();
        let started = web_time::Instant::now();
        validate_version(document.version)?;
        let version = document.version;

        // Programmatically added table entries may carry NULL handles
        // (Layer::new + layers.add never assigns one). DWG table records
        // must each carry a real handle - a record written under handle 0
        // is dropped by the handle map and disappears from the re-opened
        // drawing. Assign fresh handles on a cloned document up front so
        // the controls, entries and handle map all agree (issue #51/#64
        // class of bug).
        let mut owned;
        let document: &CadDocument = if document.has_null_table_entries()
            || document.version < DxfVersion::AC1027
            || has_missing_classes(document)
        {
            owned = document.clone();
            if owned.has_null_table_entries() {
                owned.assign_table_entry_handles();
            }
            if owned.version < DxfVersion::AC1027 {
                // A table read from a file of this version is already valid
                // for it, and the verbatim records copied from that file
                // carry its class numbers: leave it as it is.
                if owned.dwg_source_version != Some(owned.version) {
                    prepare_legacy_classes(&mut owned);
                }
            }
            // Entities and objects added after reading (a MULTILEADER drawn
            // or pasted in, an evaluated dynamic block's
            // AcDbBlockRepresentationData, a drawing variable) need their
            // class whatever the version; the verbatim table only gains
            // entries at its end, so the numbers it carries stay valid.
            add_missing_classes(&mut owned);
            if owned.version < DxfVersion::AC1027 {
                prepare_legacy_document(&mut owned);
                crate::objects::store_table_style_roundtrip(&mut owned);
                crate::objects::store_visual_style_roundtrip(&mut owned);
            }
            // AutoCAD rebuilds the tables of an R2000 drawing from their
            // roundtrip records, for the objects the recompose record lists;
            // `entget` on a table left out of it ends in an access violation.
            if owned.version == DxfVersion::AC1015 {
                let mut listed = std::borrow::Cow::Owned(owned);
                crate::objects::prepare_table_entity_roundtrip(&mut listed);
                crate::objects::prepare_table_recompose_data(&mut listed);
                owned = listed.into_owned();
            }
            &owned
        } else {
            document
        };

        validate_xdata_sizes(document)?;
        crate::objects::validate_action_lists(document, document.version)?;
        let result = if uses_ac21_format(version) {
            write_ac21(&mut output, document, version)
        } else if uses_paged_format(version) {
            write_ac18(&mut output, document, version)
        } else {
            write_ac15(&mut output, document, version)
        };
        if perf {
            diagnostic!(
                "[perf] dwg-write total={:.1}ms version={:?} entities={} objects={}",
                started.elapsed().as_secs_f64() * 1000.0,
                version,
                document.entities().count(),
                document.objects.len(),
            );
        }
        result
    }

    /// Write an AC21 DWG file **without LZ77 compression** (diagnostic).
    ///
    /// Pages are still RS-encoded but LZ77 is bypassed, storing raw data.
    /// Useful for isolating whether a read error is caused by compression
    /// or by the object data itself.
    pub fn write_to_file_no_lz77<P: AsRef<Path>>(path: P, document: &CadDocument) -> Result<()> {
        validate_unknown_records(document)?;
        crate::objects::validate_dwg_mixed_cells(document)?;
        let file = File::create(path)?;
        let writer = BufWriter::new(file);
        Self::write_to_writer_no_lz77(writer, document)
    }

    /// Write an AC21 DWG without LZ77 to any `Write + Seek` output.
    pub fn write_to_writer_no_lz77<W: Write + Seek>(
        mut output: W,
        document: &CadDocument,
    ) -> Result<()> {
        validate_unknown_records(document)?;
        crate::objects::validate_dwg_mixed_cells(document)?;
        validate_version(document.version)?;
        let mut prepared = crate::io::loft_parameters::prepared(document);
        prepare_multiline_attributes(&mut prepared);
        prepare_surface_classes(&mut prepared);
        prepare_map_image_class(&mut prepared);
        prepare_unique_parts(&mut prepared);
        prepare_references(
            &mut prepared,
            document.dwg_source_version == Some(document.version),
        );
        prepare_xdata_apps(&mut prepared);
        prepare_table_keys(&mut prepared);
        prepare_active_viewport_elevation(&mut prepared);
        prepare_overall_viewports(&mut prepared);
        prepare_roundtrip_records(&mut prepared);
        crate::objects::prepare_dwg_mixed_cells(&mut prepared);
        solid_history::fold(&mut prepared);
        prepare_plot_style_name_dictionary(&mut prepared);
        // R2010+ style records own their starting table; older ones keep it
        // in the extension dictionary.
        let in_dictionary = prepared.version < DxfVersion::AC1024;
        crate::objects::prepare_table_style_templates(&mut prepared, in_dictionary);
        prepare_book_colors(&mut prepared)?;
        crate::objects::validate_action_lists(document, document.version)?;
        write_ac21_impl(&mut output, prepared.as_ref(), document.version, true)
    }

    /// Write a DWG file to a byte vector (useful for testing).
    pub fn write_to_vec(document: &CadDocument) -> Result<Vec<u8>> {
        let mut buffer = Cursor::new(Vec::new());
        Self::write_to_writer(&mut buffer, document)?;
        Ok(buffer.into_inner())
    }

    /// Records a DWG save of `document` writes as they are although readers
    /// built on ODA refuse the file over them (#370).
    ///
    /// An empty name is legal in DWG only on a shape-file STYLE. The unnamed
    /// ordinary STYLE that linetype shape segments draw from is written with
    /// the shape-file flag (#311) and is not listed. Every other record with
    /// an empty name is written unchanged under its handle and listed here
    /// with its table; the writer does not rename it, that is the caller's
    /// choice. A record without a handle is listed with the null handle, as
    /// the save assigns one. Empty for R12, whose tables are written by the
    /// R12 writer.
    pub fn write_diagnostics(document: &CadDocument) -> Vec<DwgWriteDiagnostic> {
        if document.version == DxfVersion::AC1009 {
            return Vec::new();
        }
        fn unnamed<'a, T: crate::tables::TableEntry + 'a>(
            table: &'static str,
            entries: impl Iterator<Item = &'a T>,
            records: &mut Vec<(&'static str, Handle)>,
        ) {
            records.extend(
                entries
                    .filter(|entry| entry.name().is_empty())
                    .map(|entry| (table, entry.handle())),
            );
        }
        let shape_files = unnamed_shape_styles(document);
        let mut records = Vec::new();
        unnamed("BLOCK_RECORD", document.block_records.iter(), &mut records);
        unnamed("LAYER", document.layers.iter(), &mut records);
        let styles = document
            .text_styles
            .iter()
            .filter(|style| !style.is_shape_file && !shape_files.contains(&style.handle));
        unnamed("STYLE", styles, &mut records);
        unnamed("LTYPE", document.line_types.iter(), &mut records);
        unnamed("VIEW", document.views.iter(), &mut records);
        unnamed("UCS", document.ucss.iter(), &mut records);
        unnamed("VPORT", document.vports.iter(), &mut records);
        unnamed("APPID", document.app_ids.iter(), &mut records);
        unnamed("DIMSTYLE", document.dim_styles.iter(), &mut records);
        records
            .into_iter()
            .map(|(table, handle)| DwgWriteDiagnostic {
                code: "unnamed-table-record".to_string(),
                table: table.to_string(),
                handle,
                message: format!(
                    "{table} {:#X} has an empty name and is written unchanged; \
                     readers built on ODA refuse a DWG with an unnamed {table} record",
                    handle.value()
                ),
            })
            .collect()
    }
}

/// A record a DWG save writes as it is although other readers may refuse the
/// file over it. Listed by [`DwgWriter::write_diagnostics`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DwgWriteDiagnostic {
    /// Stable identifier of the kind, such as `unnamed-table-record`.
    pub code: String,
    /// Symbol table of the record, such as `LAYER` or `APPID`.
    pub table: String,
    /// Handle of the record.
    pub handle: Handle,
    /// Human-readable description.
    pub message: String,
}

/// Handles of the unnamed ordinary STYLE records that linetype shape segments
/// draw from: the shape file behind complex linetypes, stored without its
/// flag (#311). An empty name is legal in DWG only on a shape-file STYLE, so
/// the writer writes these with the flag; the document keeps them as they
/// are (#370).
pub(crate) fn unnamed_shape_styles(document: &CadDocument) -> std::collections::HashSet<Handle> {
    use crate::tables::linetype::LineTypeComplexContent;
    let unnamed: std::collections::HashSet<Handle> = document
        .text_styles
        .iter()
        .filter(|style| !style.is_shape_file && style.name.is_empty() && !style.handle.is_null())
        .map(|style| style.handle)
        .collect();
    if unnamed.is_empty() {
        return unnamed;
    }
    document
        .line_types
        .iter()
        .flat_map(|linetype| linetype.elements.iter())
        .filter_map(|element| element.complex.as_ref())
        .filter(|complex| {
            matches!(complex.content, LineTypeComplexContent::Shape { .. })
                && unnamed.contains(&complex.style_handle)
        })
        .map(|complex| complex.style_handle)
        .collect()
}

pub(crate) fn prepare_active_viewport_elevation(document: &mut std::borrow::Cow<'_, CadDocument>) {
    let elevation = document.header.elevation;
    let needs_elevation = elevation != 0.0
        && document.vports.iter().any(|viewport| {
            viewport.name.eq_ignore_ascii_case("*ACTIVE") && viewport.ucs_elevation == 0.0
        });
    if needs_elevation {
        // CAD hosts activate the VPORT's UCS elevation when loading the file,
        // so a default zero viewport would mask the nonzero header setting.
        for viewport in document.to_mut().vports.iter_mut() {
            if viewport.name.eq_ignore_ascii_case("*ACTIVE") && viewport.ucs_elevation == 0.0 {
                viewport.ucs_elevation = elevation;
            }
        }
    }
}

/// Give each paper-space layout whose viewports all carry an ID above 1 (no
/// overall viewport) an overall viewport the size of its paper, first in its viewport list.
///
/// A DWG keeps no viewport IDs: a reader takes the first viewport of the
/// layout's list for the overall one. A layout written from a DXF that only
/// holds the authored viewports would hand that role to the first of them,
/// and its view would be lost. AutoCAD adds the overall viewport when it
/// loads such a DXF; this does the same before the DWG is written (#1644).
fn prepare_overall_viewports(document: &mut std::borrow::Cow<'_, CadDocument>) {
    use crate::entities::{EntityType, Viewport, ViewportStatusFlags};
    use crate::objects::ObjectType;
    use crate::types::Vector3;
    let mut missing = Vec::new();
    for block in document.block_records.iter().filter(|block| block.is_paper_space()) {
        let ids: Vec<i16> = block
            .entity_handles
            .iter()
            .filter_map(|handle| match document.get_entity(*handle) {
                Some(EntityType::Viewport(viewport)) => Some(viewport.id),
                _ => None,
            })
            .collect();
        // Only explicit IDs tell: an ID of 0 is unnumbered and may well be
        // the overall viewport.
        if ids.is_empty() || ids.iter().any(|id| *id <= 1) {
            continue;
        }
        let layout = document.objects.iter().find_map(|(handle, object)| match object {
            ObjectType::Layout(layout) if layout.block_record == block.handle => {
                Some((*handle, layout))
            }
            _ => None,
        });
        let Some((layout_handle, layout)) = layout else {
            continue;
        };
        missing.push((block.handle, layout_handle, paper_area(layout)));
    }
    if missing.is_empty() {
        return;
    }
    let document = document.to_mut();
    for (block_handle, layout_handle, (min, max)) in missing {
        let mut viewport = Viewport::new();
        viewport.common.owner_handle = block_handle;
        viewport.id = 1;
        viewport.status = ViewportStatusFlags::default_on();
        viewport.center = Vector3::new((min.0 + max.0) / 2.0, (min.1 + max.1) / 2.0, 0.0);
        viewport.width = max.0 - min.0;
        viewport.height = max.1 - min.1;
        viewport.view_center = viewport.center;
        viewport.view_height = viewport.height;
        let handle = document.push_entity(EntityType::Viewport(Box::new(viewport)));
        if let Some(block) = document.block_records.iter_mut().find(|b| b.handle == block_handle) {
            block.entity_handles.retain(|h| *h != handle);
            block.entity_handles.insert(0, handle);
        }
        if let Some(ObjectType::Layout(layout)) = document.objects.get_mut(&layout_handle) {
            layout.viewports.retain(|h| *h != handle);
            layout.viewports.insert(0, handle);
            if layout.viewport.is_null() {
                layout.viewport = handle;
            }
        }
    }
}

/// A layout's paper in paper units: its limits, or the paper size of its
/// plot settings when the limits are empty.
fn paper_area(layout: &crate::objects::Layout) -> ((f64, f64), (f64, f64)) {
    let (min, max) = (layout.min_limits, layout.max_limits);
    if max.0 > min.0 && max.1 > min.1 {
        return (min, max);
    }
    let (mut width, mut height) = (layout.paper_width, layout.paper_height);
    if layout.plot_rotation % 2 == 1 {
        std::mem::swap(&mut width, &mut height);
    }
    if layout.plot_paper_units == 0 {
        width /= 25.4;
        height /= 25.4;
    }
    if width > 0.0 && height > 0.0 {
        ((0.0, 0.0), (width, height))
    } else {
        ((0.0, 0.0), (297.0, 210.0))
    }
}

/// A DWG XDATA block is framed by a signed 16-bit size, so one application's
/// record on one entity holds at most 32,767 bytes. Refuse the save rather
/// than drop a larger record from the file (#842). The writer adds the pair of
/// `mark_object_version` to the ACAD data of some objects of an older version,
/// which counts as well (#1940). Before 2007 a string in it is framed by one
/// byte: a longer one would break the values around it.
fn validate_xdata_sizes(document: &CadDocument) -> Result<()> {
    let wide = document.version >= DxfVersion::AC1021;
    let code_page = crate::io::dxf::code_page::dwg_code_page_index(&document.header.code_page);
    let encoding = crate::io::dxf::code_page::encoding_from_dwg_code_page(code_page);
    let long_string = |text: &str| -> Option<usize> {
        if wide {
            return None;
        }
        let bytes = crate::io::dxf::code_page::encode_legacy_string(text, encoding).len();
        (bytes > u8::MAX as usize).then_some(bytes)
    };
    let string_error = |application: &str, handle: Handle, bytes: usize| {
        DxfError::Encoding(format!(
            "XDATA of {application} on {handle} has a string of {bytes} bytes; a DWG before 2007 holds at most {}",
            u8::MAX
        ))
    };
    // Blocks read from a DWG and not edited since are written as they were.
    let verbatim = |handle: Handle,
                    xdata: &crate::xdata::ExtendedData,
                    values: &[crate::xdata::XDataValue]| {
        document
            .dwg_source_version
            .is_none_or(|source| source < DxfVersion::AC1021)
            && xdata
                .raw_dwg_eed
                .iter()
                .chain(document.eed_by_handle.get(&handle).into_iter().flatten())
                .any(|(_, raw)| {
                    crate::io::dwg::eed_codec::decode_values(raw, false, |layer| {
                        document
                            .layers
                            .iter()
                            .find(|l| l.handle.value() == layer)
                            .map(|l| l.name.clone())
                    })
                    .is_some_and(|decoded| decoded == values)
                })
    };
    let layer_app = crate::tables::layer::LAYER_DESCRIPTION_APP;
    let check = |handle: Handle, xdata: &crate::xdata::ExtendedData, marked: bool| -> Result<()> {
        for record in xdata.records() {
            // A layer's description, the second string of its record, is written
            // from its own field, checked below.
            let from_field = record.application_name.eq_ignore_ascii_case(layer_app)
                && document.layers.iter().any(|l| l.handle == handle);
            let strings = record.values.iter().filter_map(|value| match value {
                crate::xdata::XDataValue::String(text) => Some(text),
                _ => None,
            });
            let too_long = strings
                .enumerate()
                .filter(|(index, _)| !(from_field && *index == 1))
                .find_map(|(_, text)| long_string(text));
            if let Some(bytes) = too_long {
                if !verbatim(handle, xdata, &record.values) {
                    return Err(string_error(&record.application_name, handle, bytes));
                }
            }
            let mut values = std::borrow::Cow::Borrowed(&record.values);
            if marked && record.application_name.eq_ignore_ascii_case("ACAD") {
                crate::xdata::mark_object_version(values.to_mut(), true);
            }
            let bytes = crate::io::dwg::eed_codec::encode_values_with_encoding(
                wide,
                &values,
                encoding,
                code_page,
                |_| 0,
            );
            if bytes.len() > i16::MAX as usize {
                return Err(DxfError::Encoding(format!(
                    "XDATA of {} on {} encodes to {} bytes; a DWG XDATA block holds at most {}",
                    record.application_name,
                    handle,
                    bytes.len(),
                    i16::MAX
                )));
            }
        }
        Ok(())
    };
    // The objects the writer marks: `write_light`, `write_surface`,
    // `write_dynamic_block` and the visual styles.
    use crate::objects::ObjectType;
    let before_r2007 = document.version < DxfVersion::AC1021;
    let before_r2010 = document.version < DxfVersion::AC1024;
    for entity in document.entities() {
        let common = entity.common();
        let marked = match entity {
            crate::entities::EntityType::Light(_) => before_r2010,
            crate::entities::EntityType::Surface(surface) => {
                use crate::entities::SurfaceKind::{Extruded, Swept};
                before_r2007 && matches!(surface.kind, Extruded | Swept)
            }
            _ => false,
        };
        check(common.handle, &common.extended_data, marked)?;
        for part in crate::document::part_commons(entity) {
            check(part.handle, &part.extended_data, false)?;
        }
        for (handle, data) in crate::document::subentity_records(entity) {
            if let Some(data) = data {
                check(handle, &data.extended_data, false)?;
            }
        }
    }
    // Table records, dictionaries and other non-entity objects (#849).
    for (handle, xdata) in crate::document::in_key_order(&document.object_xdata) {
        let marked = match document.objects.get(handle) {
            Some(ObjectType::VisualStyle(_)) => before_r2010,
            Some(ObjectType::DynamicBlock(object)) => {
                before_r2007
                    && matches!(
                        object.dxf_name.as_str(),
                        "ACSH_EXTRUSION_CLASS" | "ACSH_SWEEP_CLASS"
                    )
            }
            _ => false,
        };
        check(*handle, xdata, marked)?;
    }
    for layer in document.layers.iter() {
        if let Some(bytes) = long_string(&layer.description) {
            return Err(string_error(layer_app, layer.handle, bytes));
        }
    }
    Ok(())
}

fn validate_unknown_records(document: &CadDocument) -> Result<()> {
    for entity in document.entities() {
        if document.version < DxfVersion::AC1018 {
            if let crate::entities::EntityType::Insert(insert) = entity {
                for attribute in &insert.attributes {
                    if attribute
                        .common
                        .color_name
                        .as_ref()
                        .is_some_and(|name| !name.is_empty())
                        || attribute
                            .common
                            .color_book_handle
                            .is_some_and(|handle| !handle.is_null())
                    {
                        return Err(DxfError::NotImplemented(format!(
                            "Named color on attribute {} requires DWG R2004 or later",
                            attribute.common.handle
                        )));
                    }
                }
            }
        }
        if document.version < DxfVersion::AC1018
            && (entity
                .common()
                .color_name
                .as_ref()
                .is_some_and(|name| !name.is_empty())
                || entity
                    .common()
                    .color_book_handle
                    .is_some_and(|handle| !handle.is_null()))
        {
            return Err(DxfError::NotImplemented(format!(
                "Named color on entity {} requires DWG R2004 or later",
                entity.common().handle
            )));
        }
        if let crate::entities::EntityType::Extended(entity) = entity {
            if let Some((toolset, data)) = entity.data.toolset_record() {
                if data.raw_dwg_data.is_none()
                    || data
                        .dwg_source_version
                        .is_some_and(|version| version != document.version)
                    || document.version == DxfVersion::AC1009
                {
                    return Err(DxfError::NotImplemented(format!(
                        "Cannot encode {} entity {} at handle {} as DWG {:?}: compatible raw DWG data is required",
                        toolset.name(), data.dxf_name, entity.common.handle, document.version
                    )));
                }
                DwgObjectWriter::validate_aec_record(
                    data,
                    document.version,
                )?;
            }
        }
        if let crate::entities::EntityType::Extended(entity) = entity {
            // An SPDS format entity has no model: its vendor schema is not
            // public, so only its raw bytes can be written. Without bytes of
            // the target version the record would go out empty.
            if let crate::entities::ExtendedEntityData::Format(data) = &entity.data {
                if data.raw_dwg_data.is_none()
                    || data
                        .raw_dwg_version
                        .is_some_and(|version| version != document.version)
                    || document.version == DxfVersion::AC1009
                {
                    return Err(DxfError::NotImplemented(format!(
                        "Cannot encode SPDS format entity at handle {} as DWG {:?}: compatible raw DWG data is required",
                        entity.common.handle, document.version
                    )));
                }
            }
        }
        if let crate::entities::EntityType::Unknown(entity) = entity {
            if entity.raw_dwg_data.is_none()
                || entity
                    .dwg_source_version
                    .is_some_and(|version| version != document.version)
                || document.version == DxfVersion::AC1009
            {
                return Err(DxfError::NotImplemented(format!(
                    "Cannot encode custom entity {} at handle {} as DWG {:?}: compatible raw DWG data is required",
                    entity.dxf_name, entity.common.handle, document.version
                )));
            }
        }
    }
    for (_, object) in objects_in_handle_order(document) {
        // left out by the writer, so whatever its bytes are cannot matter
        if document.is_unwritten_object(object) {
            continue;
        }
        if let Some((toolset, object)) = object.toolset_record() {
            if object.raw_dwg_data.is_none()
                || object
                    .raw_dwg_version
                    .is_some_and(|version| version != document.version)
                || document.version == DxfVersion::AC1009
            {
                return Err(DxfError::NotImplemented(format!(
                    "Cannot encode {} object {} at handle {} as DWG {:?}: compatible raw DWG data is required",
                    toolset.name(), object.dxf_name, object.handle, document.version
                )));
            }
            DwgObjectWriter::validate_aec_object(object, document.version)?;
        }
        if let crate::objects::ObjectType::DynamicBlock(value) = object {
            if let crate::objects::DynamicBlockData::PropertiesTable(table) = &value.data {
                let supported = table
                    .fields
                    .iter()
                    .all(|field| matches!((field.code, &field.value),
                        (90..=99, crate::objects::BlockPropertiesTableValue::Integer(_))
                        | (170..=179, crate::objects::BlockPropertiesTableValue::Integer(_))
                        | (290..=299, crate::objects::BlockPropertiesTableValue::Boolean(_))
                        | (140..=149, crate::objects::BlockPropertiesTableValue::Real(_))
                        | (300..=309, crate::objects::BlockPropertiesTableValue::Text(_))
                        | (340..=349, crate::objects::BlockPropertiesTableValue::Handle(_))
                    ));
                if !supported {
                    return Err(DxfError::NotImplemented(format!(
                        "Cannot encode Block Properties Table at handle {} as DWG: a field uses an unsupported value type",
                        value.handle
                    )));
                }
            }
        }
        if let crate::objects::ObjectType::Unknown {
            type_name,
            handle,
            raw_dwg_data,
            raw_dwg_version,
            ..
        } = object
        {
            if raw_dwg_data.is_none()
                || raw_dwg_version.is_some_and(|version| version != document.version)
                || document.version == DxfVersion::AC1009
            {
                return Err(DxfError::NotImplemented(format!(
                    "Cannot encode custom object {type_name} at handle {handle} as DWG {:?}: compatible raw DWG data is required",
                    document.version
                )));
            }
        }
    }
    Ok(())
}

fn prepare_book_colors(document: &mut std::borrow::Cow<'_, CadDocument>) -> Result<()> {
    use crate::objects::{BookColor, ObjectType};
    let mut missing = Vec::new();
    let mut collect = |owner, attribute_index, common: &crate::entities::EntityCommon| {
        let Some(name) = common.color_name.as_ref().filter(|name| !name.is_empty()) else {
            return;
        };
        let existing = common
            .color_book_handle
            .and_then(|handle| document.objects.get(&handle));
        if let Some(ObjectType::BookColor(color)) = existing {
            let identity = crate::io::dxf::join_color_book_name(
                Some(&color.book_name),
                Some(&color.color_name),
            );
            if identity
                .as_ref()
                .is_some_and(|identity| identity.eq_ignore_ascii_case(name))
                && color.color == common.color
            {
                return;
            }
        }
        missing.push((owner, attribute_index, common.color, name.clone()));
    };
    for entity in document.entities() {
        let owner = entity.common().handle;
        collect(owner, None, entity.common());
        if let crate::entities::EntityType::Insert(insert) = entity {
            for (index, attribute) in insert.attributes.iter().enumerate() {
                collect(owner, Some(index), &attribute.common);
            }
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    if document.version < DxfVersion::AC1018 {
        return Err(DxfError::NotImplemented(
            "Named entity colors require DWG R2004 or later".to_string(),
        ));
    }
    let output = document.to_mut();
    output.synchronize_handle_allocator();
    for (entity_handle, attribute_index, color, name) in missing {
        let (book_name, color_name) = crate::io::dxf::split_color_book_name(&name);
        let book_name = book_name.unwrap_or_default();
        let color_name = color_name.unwrap_or_default();
        let existing = output
            .objects
            .iter()
            .find_map(|(handle, object)| match object {
                ObjectType::BookColor(value)
                    if value.book_name == book_name
                        && value.color_name == color_name
                        && value.color == color =>
                {
                    Some(*handle)
                }
                _ => None,
            });
        let handle = existing.unwrap_or_else(|| {
            let handle = output.allocate_handle();
            let mut value = BookColor::new();
            value.handle = handle;
            value.owner = output.header.named_objects_dict_handle;
            value.color = color;
            value.book_name = book_name;
            value.color_name = color_name;
            output.objects.insert(handle, ObjectType::BookColor(value));
            handle
        });
        if let Some(entity) = output.get_entity_mut(entity_handle) {
            let common = if let Some(index) = attribute_index {
                let crate::entities::EntityType::Insert(insert) = entity else {
                    continue;
                };
                &mut insert.attributes[index].common
            } else {
                entity.common_mut()
            };
            common.color_book_handle = Some(handle);
        }
    }
    Ok(())
}

/// Repair relationships that are stored in both directions in a DWG database.
/// The caller's document stays unchanged; corrections exist only in the output
/// copy.
pub(crate) fn prepare_database_references(document: &mut std::borrow::Cow<'_, CadDocument>) {
    prepare_references(document, false);
}

fn prepare_references(document: &mut std::borrow::Cow<'_, CadDocument>, same_version_dwg: bool) {
    use crate::entities::EntityType;
    use crate::objects::ObjectType;
    use std::collections::{HashMap, HashSet};

    let mut missing_hatch_reactors = Vec::new();
    let mut invalid_hatches = Vec::new();
    let mut table_repairs = Vec::new();
    let mut table_style_repairs = Vec::new();
    let mut mline_repairs = Vec::new();
    let mut underlay_reactors = Vec::new();
    for entity in document.entities() {
        match entity {
            EntityType::Hatch(hatch) => {
                if !hatch.is_associative {
                    continue;
                }
                let boundaries: Vec<Handle> = hatch
                    .paths
                    .iter()
                    .flat_map(|path| path.boundary_handles.iter().copied())
                    .collect();
                // A normal save need not repair a pre-existing one-way link.
                // Keep the repair for new links and deleted boundaries.
                let source = document
                    .source_hatch_links
                    .get(&hatch.common.handle)
                    .filter(|links| {
                        same_version_dwg
                            && links
                                .paths
                                .iter()
                                .eq(hatch.paths.iter().map(|p| &p.boundary_handles))
                    });
                if (boundaries.is_empty() && source.is_none())
                    || boundaries
                        .iter()
                        .any(|handle| document.get_entity(*handle).is_none())
                {
                    invalid_hatches.push(hatch.common.handle);
                    continue;
                }
                for boundary_handle in boundaries {
                    if source.is_some_and(|links| links.missing.contains(&boundary_handle)) {
                        continue;
                    }
                    if document
                        .get_entity(boundary_handle)
                        .is_some_and(|boundary| {
                            !boundary.common().reactors.contains(&hatch.common.handle)
                        })
                    {
                        missing_hatch_reactors.push((boundary_handle, hatch.common.handle));
                    }
                }
            }
            EntityType::Table(table) => {
                if table
                    .table_style_handle
                    .is_none_or(|handle| handle.is_null())
                {
                    let style = document
                        .objects
                        .get(&document.header.named_objects_dict_handle)
                        .and_then(|object| match object {
                            ObjectType::Dictionary(root) => root.get("ACAD_TABLESTYLE"),
                            _ => None,
                        })
                        .and_then(|handle| document.objects.get(&handle))
                        .and_then(|object| match object {
                            ObjectType::Dictionary(styles) => styles
                                .get(&document.header.current_table_style_name)
                                .or_else(|| styles.get("Standard")),
                            _ => None,
                        })
                        .filter(|handle| {
                            matches!(
                                document.objects.get(handle),
                                Some(ObjectType::TableStyle(_))
                            )
                        });
                    if let Some(style) = style {
                        table_style_repairs.push((table.common.handle, style));
                    }
                }
                let resolved = table
                    .block_record_handle
                    .filter(|handle| !handle.is_null())
                    .and_then(|handle| {
                        document
                            .block_records
                            .iter()
                            .find(|record| record.handle == handle)
                    })
                    .or_else(|| document.block_records.get(&table.block_name));
                if resolved.is_none_or(|record| {
                    table.block_record_handle != Some(record.handle)
                        || table.block_name != record.name
                        || record.handle.is_null()
                        || record.block_entity_handle.is_null()
                        || record.block_end_handle.is_null()
                }) {
                    table_repairs.push((
                        table.common.handle,
                        resolved
                            .map(|record| record.name.clone())
                            .unwrap_or_else(|| table.block_name.clone()),
                    ));
                }
            }
            EntityType::MLine(mline)
                if mline.style_handle.is_none_or(|handle| handle.is_null()) =>
            {
                let style = document
                    .objects
                    .iter()
                    .find_map(|(handle, object)| match object {
                        ObjectType::MLineStyle(style)
                            if style.name.eq_ignore_ascii_case(&mline.style_name) =>
                        {
                            Some(*handle)
                        }
                        _ => None,
                    })
                    .unwrap_or(document.header.current_multiline_style_handle);
                if !style.is_null() {
                    mline_repairs.push((mline.common.handle, style));
                }
            }
            EntityType::Underlay(underlay) => {
                if let Some(ObjectType::UnderlayDefinition(definition)) =
                    document.objects.get(&underlay.definition_handle)
                {
                    if !definition.reactors.contains(&underlay.common.handle) {
                        underlay_reactors
                            .push((underlay.definition_handle, underlay.common.handle));
                    }
                }
            }
            _ => {}
        }
    }

    let root_handle = document.header.named_objects_dict_handle;
    let layout_dictionary = document
        .objects
        .get(&root_handle)
        .and_then(|object| match object {
            ObjectType::Dictionary(dictionary) => dictionary.get("ACAD_LAYOUT"),
            _ => None,
        })
        .unwrap_or(document.header.acad_layout_dict_handle);
    let layout_names: HashMap<Handle, String> = document
        .objects
        .iter()
        .filter_map(|(handle, object)| match object {
            ObjectType::Layout(layout) => Some((*handle, layout.name.clone())),
            _ => None,
        })
        .collect();
    let layout_dictionary_needs_repair = document
        .objects
        .get(&layout_dictionary)
        .and_then(|object| match object {
            ObjectType::Dictionary(dictionary) => Some(dictionary),
            _ => None,
        })
        .is_some_and(|dictionary| {
            let targets: HashSet<Handle> = dictionary
                .entries
                .iter()
                .filter_map(|(key, handle)| {
                    layout_names
                        .get(handle)
                        .filter(|name| *name == key)
                        .map(|_| *handle)
                })
                .collect();
            dictionary.entries.len() != targets.len() || targets.len() != layout_names.len()
        });

    if missing_hatch_reactors.is_empty()
        && invalid_hatches.is_empty()
        && table_repairs.is_empty()
        && table_style_repairs.is_empty()
        && mline_repairs.is_empty()
        && underlay_reactors.is_empty()
        && !layout_dictionary_needs_repair
    {
        return;
    }

    let output = document.to_mut();
    for (handle, style) in table_style_repairs {
        if let Some(EntityType::Table(table)) = output.get_entity_mut(handle) {
            table.table_style_handle = Some(style);
        }
    }
    for (definition, reactor) in underlay_reactors {
        if let Some(ObjectType::UnderlayDefinition(definition)) =
            output.objects.get_mut(&definition)
        {
            if !definition.reactors.contains(&reactor) {
                definition.reactors.push(reactor);
            }
        }
    }
    for (handle, style) in mline_repairs {
        if let Some(EntityType::MLine(mline)) = output.get_entity_mut(handle) {
            mline.style_handle = Some(style);
        }
    }
    if !table_repairs.is_empty() {
        output.synchronize_handle_allocator();
        for (table_handle, requested_name) in table_repairs {
            let existing = if !requested_name.is_empty() {
                output.block_records.get(&requested_name).cloned()
            } else {
                None
            };
            let (block_record_handle, block_name) = if let Some(mut record) = existing {
                if record.name.starts_with("*T") {
                    record.flags.anonymous = true;
                }
                if record.handle.is_null() {
                    record.handle = output.allocate_handle();
                }
                if record.block_entity_handle.is_null() {
                    record.block_entity_handle = output.allocate_handle();
                }
                if record.block_end_handle.is_null() {
                    record.block_end_handle = output.allocate_handle();
                }
                let result = (record.handle, record.name.clone());
                output.block_records.add_or_replace(record);
                result
            } else {
                let name = if requested_name.is_empty() {
                    let mut index = 1;
                    while output.block_records.get(&format!("*T{index}")).is_some() {
                        index += 1;
                    }
                    format!("*T{index}")
                } else {
                    requested_name
                };
                let mut record = crate::tables::BlockRecord::new(&name);
                record.handle = output.allocate_handle();
                record.block_entity_handle = output.allocate_handle();
                record.block_end_handle = output.allocate_handle();
                record.flags.anonymous = name.starts_with('*');
                let handle = record.handle;
                output
                    .block_records
                    .add(record)
                    .expect("new table block name is unique");
                (handle, name)
            };
            if let Some(EntityType::Table(table)) = output.get_entity_mut(table_handle) {
                table.block_record_handle = Some(block_record_handle);
                table.block_name = block_name;
            }
        }
    }
    for (boundary_handle, hatch_handle) in missing_hatch_reactors {
        if let Some(boundary) = output.get_entity_mut(boundary_handle) {
            if !boundary.common().reactors.contains(&hatch_handle) {
                boundary.common_mut().reactors.push(hatch_handle);
            }
        }
    }
    for hatch_handle in invalid_hatches {
        if let Some(EntityType::Hatch(hatch)) = output.get_entity_mut(hatch_handle) {
            hatch.is_associative = false;
            for path in &mut hatch.paths {
                path.boundary_handles.clear();
            }
        }
    }

    if layout_dictionary_needs_repair {
        if let Some(ObjectType::Dictionary(dictionary)) = output.objects.get_mut(&layout_dictionary)
        {
            dictionary.entries.clear();
            let mut layouts: Vec<_> = layout_names.into_iter().collect();
            layouts.sort_by_key(|(handle, _)| handle.value());
            let mut names = HashSet::new();
            for (handle, name) in layouts {
                if names.insert(name.clone()) {
                    dictionary.entries.push((name, handle));
                }
            }
        }
        #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
        for object in output.objects.values_mut() {
            if let ObjectType::Layout(layout) = object {
                layout.owner = layout_dictionary;
            }
        }
    }
}

/// Surface records use class numbers, not fixed object codes. Documents created
/// from scratch or opened before a surface subtype was added may lack its class.
/// Append only missing classes on the output copy, retaining existing class
/// order, numbers, and metadata for every other object in the drawing.
fn prepare_surface_classes(document: &mut std::borrow::Cow<'_, CadDocument>) {
    use crate::entities::{EntityType, SurfaceKind};

    let mut missing = Vec::new();
    for entity in document.entities() {
        let EntityType::Surface(surface) = entity else {
            continue;
        };
        let kind = surface.kind.for_version(document.version);
        let name = kind.dxf_name();
        if document.classes.contains(name) || missing.iter().any(|(dxf, _)| *dxf == name) {
            continue;
        }
        let cpp = match kind {
            SurfaceKind::Generic => "AcDbSurface",
            SurfaceKind::Plane => "AcDbPlaneSurface",
            SurfaceKind::Extruded => "AcDbExtrudedSurface",
            SurfaceKind::Lofted => "AcDbLoftedSurface",
            SurfaceKind::Revolved => "AcDbRevolvedSurface",
            SurfaceKind::Swept => "AcDbSweptSurface",
            SurfaceKind::Nurb => "AcDbNurbSurface",
        };
        missing.push((name, cpp));
    }
    if missing.is_empty() {
        return;
    }
    let output = document.to_mut();
    for (name, cpp) in missing {
        output
            .classes
            .add_or_update(crate::classes::DxfClass::new_entity(name, cpp));
    }
}

/// The crate models GEOMAPIMAGE as a class object and writes it as an object
/// record, while the class is declared an entity. A reader goes by that flag,
/// so on the output copy of a drawing that holds such an object the class says
/// object, or the record is read as an entity and the map is lost.
fn prepare_map_image_class(document: &mut std::borrow::Cow<'_, CadDocument>) {
    use crate::objects::{ClassObject, ClassObjectData, ObjectType};

    if !document.objects.values().any(|object| {
        matches!(
            object,
            ObjectType::ClassObject(ClassObject {
                data: ClassObjectData::GeoMapImage(_),
                ..
            })
        )
    }) {
        return;
    }
    let classes = &mut document.to_mut().classes;
    classes.ensure_default("GEOMAPIMAGE");
    if let Some(class) = classes.get_mut_by_name("GEOMAPIMAGE") {
        class.is_an_entity = false;
        class.item_class_id = 499;
    }
}

/// Before R2018 a multiline attribute is stored the way AutoCAD down-saves
/// it: one attribute per line plus an `ACAD_MLATT` record. The reader merges
/// those back (#1525), so the writer must split them again. What the reader
/// kept for that and no line took back is left out.
fn prepare_multiline_attributes(document: &mut std::borrow::Cow<'_, CadDocument>) {
    if document.version < DxfVersion::AC1032
        && crate::io::dxf::multiline_attributes::has_multiline_attributes(document)
    {
        crate::io::dxf::multiline_attributes::split(document.to_mut());
    }
    crate::io::dxf::multiline_attributes::drop_line_dictionaries(document);
}

/// The records inside a compound entity (attributes, vertices, faces, the SEQEND) are written
/// under handles no other record of the drawing has. An entity copied within or between drawings
/// can keep the handles its source's records had, so two records were written under one handle;
/// the reader keeps one, and the copy was without its vertices or attributes, or the source was.
/// On the output copy, a handle already in use is cleared, so the writer allocates a fresh one;
/// the first claimant keeps it. The reactors and the extension dictionary stay with it too.
pub(crate) fn prepare_unique_parts(document: &mut std::borrow::Cow<'_, CadDocument>) {
    use crate::document::{clear_subentity_links, for_each_part_common, part_commons};
    use crate::entities::EntityType;
    use crate::tables::TableEntry;
    let doc = document.as_ref();
    let mut used = std::collections::HashSet::new();
    macro_rules! table {
        ($t:expr) => {
            used.insert($t.handle().value());
            used.extend($t.iter().map(|e| e.handle().value()));
        };
    }
    table!(doc.layers);
    table!(doc.line_types);
    table!(doc.text_styles);
    table!(doc.dim_styles);
    table!(doc.app_ids);
    table!(doc.views);
    table!(doc.vports);
    table!(doc.ucss);
    table!(doc.vx_table);
    table!(doc.block_records);
    for record in doc.block_records.iter() {
        used.extend([
            record.block_entity_handle.value(),
            record.block_end_handle.value(),
        ]);
    }
    used.extend(doc.objects.keys().map(|h| h.value()));
    used.extend(doc.entities().map(|e| e.common().handle.value()));
    let mut claims = |h: Handle| h.is_null() || used.insert(h.value());
    // Vertices, faces and attributes claim before any SEQEND.
    let mut parts: std::collections::HashSet<(Handle, usize)> = Default::default();
    for entity in doc.entities() {
        let owner = entity.common().handle;
        let mut claim = |n: usize, h: Handle| {
            if !claims(h) {
                parts.insert((owner, n));
            }
        };
        match entity {
            EntityType::Polyline3D(p) => {
                p.vertices.iter().enumerate().for_each(|(n, v)| claim(n, v.handle))
            }
            _ => part_commons(entity).enumerate().for_each(|(n, c)| claim(n, c.handle)),
        }
    }
    let clashes: Vec<Handle> = doc
        .entities()
        .filter(|e| match e {
            EntityType::Polyline3D(p) => p.seqend_handle.is_some_and(|h| !claims(h)),
            EntityType::PolygonMesh(mesh) => mesh.seqend_handle.is_some_and(|h| !claims(h)),
            EntityType::PolyfaceMesh(mesh) => mesh.seqend_handle.is_some_and(|h| !claims(h)),
            EntityType::Insert(i) => i.seqend_handle.is_some_and(|h| !claims(h)),
            // A copied heavy 2D polyline keeps its source's VERTEX and SEQEND handles.
            EntityType::Polyline2D(p) => {
                let vertices = p.vertices.iter().filter(|v| !claims(v.handle)).count();
                let seqend = p.seqend_handle.is_some_and(|h| !claims(h));
                vertices > 0 || seqend
            }
            _ => false,
        })
        .map(|e| e.common().handle)
        .collect();
    if clashes.is_empty() && parts.is_empty() {
        return;
    }
    let output = document.to_mut();
    let mut owners: Vec<Handle> = parts.iter().map(|(owner, _)| *owner).collect();
    owners.sort_unstable();
    owners.dedup();
    for owner in owners {
        let Some(entity) = output.get_entity_mut(owner) else {
            continue;
        };
        if let EntityType::Polyline3D(p) = entity {
            for (n, v) in p.vertices.iter_mut().enumerate() {
                if parts.contains(&(owner, n)) {
                    v.handle = Handle::NULL;
                    clear_subentity_links(&mut v.subentity);
                }
            }
            continue;
        }
        let mut n = 0;
        for_each_part_common(entity, &mut |part| {
            if parts.contains(&(owner, n)) {
                part.handle = Handle::NULL;
                part.raw_record = None;
                part.reactors.clear();
                part.xdictionary_handle = None;
            }
            n += 1;
        });
    }
    for handle in clashes {
        match output.get_entity_mut(handle) {
            Some(EntityType::Polyline3D(p)) => {
                p.seqend_handle = None;
                clear_subentity_links(&mut p.seqend_data);
            }
            Some(EntityType::PolygonMesh(mesh)) => {
                mesh.seqend_handle = None;
                clear_subentity_links(&mut mesh.seqend_data);
            }
            Some(EntityType::PolyfaceMesh(mesh)) => {
                mesh.seqend_handle = None;
                clear_subentity_links(&mut mesh.seqend_data);
            }
            Some(EntityType::Insert(i)) => {
                i.seqend_handle = None;
                clear_subentity_links(&mut i.seqend_data);
            }
            Some(EntityType::Polyline2D(p)) => {
                for v in &mut p.vertices {
                    v.handle = Handle::NULL;
                    clear_subentity_links(&mut v.subentity);
                }
                p.seqend_handle = None;
                clear_subentity_links(&mut p.seqend_data);
            }
            _ => {}
        }
    }
}

/// ACAD_PLOTSTYLENAME is a dictionary with a default entry
/// (ACDBDICTIONARYWDFLT) in every drawing AutoCAD and ODA save, and ODA refuses
/// a DWG that stores it as a plain DICTIONARY ("can't be cast to
/// AcDbDictionaryWithDefault"). DXF files of other programs carry it as a plain
/// DICTIONARY: promote it on the output copy, with `Normal` as the default
/// entry, else the first one. Its reactors and extension dictionary go to the
/// side channels the writer reads them from for this record.
fn prepare_plot_style_name_dictionary(document: &mut std::borrow::Cow<'_, CadDocument>) {
    use crate::objects::{DictionaryWithDefault, ObjectType};
    // R13/R14 have no plot style dictionary: the writer leaves it out.
    if document.version < DxfVersion::AC1015 {
        return;
    }
    let Some(handle) = document
        .named_objects_dictionary()
        .and_then(|root| root.get("ACAD_PLOTSTYLENAME"))
    else {
        return;
    };
    let Some(ObjectType::Dictionary(plain)) = document.objects.get(&handle) else {
        return;
    };
    let promoted = DictionaryWithDefault {
        handle: plain.handle,
        owner: plain.owner,
        entries: plain.entries.clone(),
        default_handle: plain
            .get("Normal")
            .or_else(|| plain.entries.first().map(|(_, entry)| *entry))
            .unwrap_or(Handle::NULL),
        duplicate_cloning: plain.duplicate_cloning,
        hard_owner: plain.hard_owner,
    };
    let reactors = plain.reactors.clone();
    let xdictionary = plain.xdictionary_handle;
    let output = document.to_mut();
    if !reactors.is_empty() {
        output.reactors_by_handle.entry(handle).or_insert(reactors);
    }
    if let Some(xdictionary) = xdictionary {
        output.xdic_by_handle.entry(handle).or_insert(xdictionary);
    }
    output
        .objects
        .insert(handle, ObjectType::DictionaryWithDefault(promoted));
}

/// XDATA names an application; AutoCAD writes its APPID record itself. A
/// document built in memory may name one with no record, and the writer
/// would drop that XDATA, so the record goes into the copy written.
pub(crate) fn prepare_xdata_apps(document: &mut std::borrow::Cow<'_, CadDocument>) {
    let missing = document.unregistered_xdata_apps();
    if !missing.is_empty() {
        document.to_mut().register_apps(missing);
    }
}

/// Re-key symbol-table entries that were renamed in place.
///
/// Tables key entries by the name captured at insertion, so a caller that
/// assigns `layer.name` through `layers.iter_mut()` leaves the entry reachable
/// only under its old name. The entity writer resolves an entity's layer by
/// name, so every entity on that layer would be written with a NULL layer hard
/// pointer — a required reference — and produces an invalid drawing (issue
/// #80). Repair the output copy only; the caller's document is untouched.
///
/// Shared with the DXF writer: the stale key desyncs the same name lookups
/// there, leaving entities pointing at a layer name the LAYER table no longer
/// defines.
pub(crate) fn prepare_table_keys(document: &mut std::borrow::Cow<'_, CadDocument>) {
    if !document.has_stale_table_keys() {
        return;
    }
    document.to_mut().resync_table_keys();
}

fn prepare_roundtrip_records(document: &mut std::borrow::Cow<'_, CadDocument>) {
    use crate::objects::{ObjectType, XRecordValue};
    let version = document.version;
    crate::document::vertex_ids::prepare_vertex_ids(document, version);
    if version < DxfVersion::AC1024 {
        return;
    }
    let key_of = |value: &XRecordValue| value.as_string().map(str::to_string);
    let mut drops: Vec<(Handle, Handle, String, bool)> = Vec::new();
    #[expect(clippy::iter_over_hash_type, reason = "the records to drop are sorted below")]
    for (handle, object) in &document.objects {
        let roundtrip_owner = match object {
            // Only a record the style's values were restored from stands in
            // for them; one beside values the style holds itself is kept.
            ObjectType::VisualStyle(style) => {
                style.properties.len() >= 58 && style.restored_from_roundtrip
            }
            ObjectType::TableStyle(style) => !style.modern_overrides.is_empty(),
            _ => false,
        };
        if !roundtrip_owner {
            continue;
        }
        let Some(dictionary) = document.extension_dictionary_handle(*handle) else {
            continue;
        };
        let Some(ObjectType::Dictionary(entries)) = document.objects.get(&dictionary) else {
            continue;
        };
        let is_visual_style = matches!(object, ObjectType::VisualStyle(_));
        for (name, child) in &entries.entries {
            let drop = match (name.as_str(), document.objects.get(child)) {
                (
                    "ACAD_ROUNDTRIP_2008_TABLESTYLE_CELLSTYLEMAP",
                    Some(ObjectType::DataObject(_)),
                ) => !is_visual_style,
                ("ACAD_XREC_ROUNDTRIP", Some(ObjectType::XRecord(record))) => {
                    let prefix = if is_visual_style {
                        "RTVS"
                    } else {
                        "ACAD_ROUNDTRIP_PRE2007_TABLESTYLE"
                    };
                    record
                        .entries
                        .iter()
                        .filter(|entry| entry.code == 102)
                        .filter_map(|entry| key_of(&entry.value))
                        .all(|key| key.starts_with(prefix) || (!is_visual_style && key.is_empty()))
                        && record.entries.iter().any(|entry| entry.code == 102)
                }
                _ => false,
            };
            if drop {
                drops.push((*handle, dictionary, name.clone(), is_visual_style));
            }
        }
    }
    if drops.is_empty() {
        return;
    }
    drops.sort_unstable();
    let document = document.to_mut();
    for (owner, dictionary, name, is_visual_style) in drops {
        let mut now_empty = false;
        if let Some(ObjectType::Dictionary(entries)) = document.objects.get_mut(&dictionary) {
            if let Some(child) = entries.get(&name) {
                entries.entries.retain(|(entry, _)| *entry != name);
                entries.hard_owner_entries.retain(|entry| *entry != name);
                now_empty = entries.entries.is_empty();
                document.objects.remove(&child);
            }
        }
        if is_visual_style && now_empty {
            document.objects.remove(&dictionary);
            document.xdic_by_handle.remove(&owner);
            if let Some(ObjectType::VisualStyle(style)) = document.objects.get_mut(&owner) {
                style.xdictionary_handle = None;
            }
        }
    }
}

/// The DXF class name an entity is declared under in the CLASSES section of a
/// file of the version.
fn entity_class_name(entity: &crate::entities::EntityType, version: DxfVersion) -> &str {
    match entity {
        crate::entities::EntityType::Surface(surface) => {
            surface.kind.for_version(version).dxf_name()
        }
        crate::entities::EntityType::Extended(entity) => entity.class_name(),
        crate::entities::EntityType::Underlay(entity) => entity.entity_name(),
        crate::entities::EntityType::Hatch(hatch) if hatch.is_mpolygon => "MPOLYGON",
        crate::entities::EntityType::Insert(insert) if insert.view_rep_handle.is_some() => {
            "ACDBVIEWREPBLOCKREFERENCE"
        }
        crate::entities::EntityType::RasterImage(image) => match &image.stored_class {
            Some(class) => &class.dxf_name,
            None => entity.as_entity().entity_type(),
        },
        _ => entity.as_entity().entity_type(),
    }
}

/// Walk `document.objects` in handle order.
///
/// `objects` is a `HashMap`, so it iterates in an order seeded per instance:
/// reading the same file twice and writing both gives two different orders.
/// The callers below turn that walk into on-disk structure - the class table
/// is positional (`500 + index`, see `DxfClassCollection::add_or_update`) and
/// names the type code of every class-registered record - so a random walk
/// would hand out a different type code on every write. Lowest handle first
/// makes the result the same file after file.
fn objects_in_handle_order(document: &CadDocument) -> Vec<(Handle, &crate::objects::ObjectType)> {
    let mut objects: Vec<_> = document
        .objects
        .iter()
        .map(|(handle, obj)| (*handle, obj))
        .collect();
    objects.sort_by_key(|(handle, _)| handle.value());
    objects
}

/// Shrink the class table to the pre-R2013 profile, keeping every class a
/// record of the document is written under.
///
/// Classes are positional: the writer numbers them 500 + index, and each
/// class-registered record takes its type code from that number. A class the
/// profile would drop while an entity or object still uses it leaves the
/// record without a valid type code, so it is kept, after the profile.
///
/// A proxy names its class by number instead (`class_id`, DXF 91): that class
/// is kept as well, and the proxy takes the class's new number once the table
/// is rebuilt. Without it the number points past the table or at another
/// class, and readers refuse the proxy (ODA: "No ClassId").
fn prepare_legacy_classes(document: &mut CadDocument) {
    let proxies = proxy_classes(document);
    // The classes of toolset records can share a DXF name.
    let entities = document.entities().filter_map(|entity| match entity {
        crate::entities::EntityType::Extended(entity) => {
            entity.data.toolset_record().map(|(_, data)| (&data.dxf_name, &data.cpp_class_name))
        }
        _ => None,
    });
    let objects = objects_in_handle_order(document)
        .into_iter()
        .filter_map(|(_, object)| object.toolset_record().map(|(_, data)| (&data.dxf_name, &data.cpp_class_name)));
    let mut named = std::collections::HashSet::new();
    let toolsets: Vec<_> = entities
        .chain(objects)
        .filter(|names| named.insert(*names))
        .filter_map(|(dxf_name, cpp_class_name)| document.classes.get_exact(dxf_name, cpp_class_name).cloned())
        .collect();
    let entity_classes = document
        .entities()
        .map(|entity| entity_class_name(entity, document.version));
    let object_classes = objects_in_handle_order(document)
        .into_iter()
        .flat_map(|(_, object)| {
            crate::io::dwg::dwg_stream_writers::object_writer::objects::object_class_names(object)
        });
    // FIELD / FIELDLIST records exist from R2004 on and are written from the
    // document's field table, not from `objects`.
    let field_classes: &[&str] = if document.version >= DxfVersion::AC1018 {
        &["FIELD", "FIELDLIST"]
    } else {
        &[]
    };
    let field_classes = field_classes
        .iter()
        .map(|name| std::borrow::Cow::Owned(name.to_string()));
    let mut seen = std::collections::HashSet::new();
    let required: Vec<_> = entity_classes
        .map(std::borrow::Cow::Borrowed)
        .chain(object_classes)
        .chain(field_classes)
        .filter_map(|name| document.classes.get_by_name(&name).cloned())
        .chain(proxies.iter().map(|(_, class)| class.clone()))
        .filter(|class| seen.insert(class.dxf_name.to_ascii_uppercase()))
        .collect();

    document.classes.retain_legacy_dwg_classes();
    for mut class in required {
        if !document.classes.contains(&class.dxf_name) {
            class.class_number = 0;
            document.classes.add_or_update(class);
        }
    }
    toolsets.into_iter().for_each(|class| document.classes.add_exact(class));

    for (proxy, class) in proxies {
        let Some(number) = document
            .classes
            .get_by_name(&class.dxf_name)
            .map(|class| i32::from(class.class_number))
        else {
            continue;
        };
        match proxy {
            ProxyRecord::Entity(handle) => {
                if let Some(crate::entities::EntityType::Extended(entity)) =
                    document.get_entity_mut(handle)
                {
                    if let crate::entities::ExtendedEntityData::Proxy(data) = &mut entity.data {
                        data.class_id = number;
                    }
                }
            }
            ProxyRecord::Object(handle) => {
                if let Some(crate::objects::ObjectType::ProxyObject(object)) =
                    document.objects.get_mut(&handle)
                {
                    object.class_id = number;
                }
            }
        }
    }
}

/// A proxy record, by handle.
enum ProxyRecord {
    Entity(Handle),
    Object(Handle),
}

/// Every proxy entity and proxy object whose `class_id` names a class of the
/// table, with that class.
fn proxy_classes(document: &CadDocument) -> Vec<(ProxyRecord, crate::classes::DxfClass)> {
    let class_of = |class_id: i32| {
        document
            .classes
            .iter()
            .find(|class| i32::from(class.class_number) == class_id)
            .cloned()
    };
    let entities = document.entities().filter_map(|entity| match entity {
        crate::entities::EntityType::Extended(extended) => match &extended.data {
            crate::entities::ExtendedEntityData::Proxy(data) => Some((
                ProxyRecord::Entity(extended.common.handle),
                class_of(data.class_id)?,
            )),
            _ => None,
        },
        _ => None,
    });
    let objects = objects_in_handle_order(document)
        .into_iter()
        .filter_map(|(handle, object)| match object {
            crate::objects::ObjectType::ProxyObject(data) => {
                Some((ProxyRecord::Object(handle), class_of(data.class_id)?))
            }
            _ => None,
        });
    entities.chain(objects).collect()
}

/// Default declarations for the classes of entities and objects that the
/// table lacks, one per class, in first-use order.
fn missing_classes<'a>(document: &'a CadDocument) -> Vec<crate::classes::DxfClass> {
    use std::borrow::Cow;

    let defaults = crate::classes::default_classes();
    // Most records share a handful of names (every LINE is "LINE"): settle
    // each name once instead of once per record.
    let mut seen: std::collections::HashSet<Cow<'a, str>> = std::collections::HashSet::new();
    let mut missing: Vec<crate::classes::DxfClass> = Vec::new();
    // `own`: the declaration a registered-class record carries itself (its
    // DXF and C++ class names), used when the defaults don't know the class.
    let mut check = |names: &[Cow<'a, str>], own: Option<crate::classes::DxfClass>| {
        if names.iter().all(|name| seen.contains(name.as_ref())) {
            return;
        }
        seen.extend(names.iter().cloned());
        if names.iter().any(|name| document.classes.contains(name)) {
            return;
        }
        let Some(class) = defaults
            .iter()
            .find(|class| {
                names
                    .iter()
                    .any(|name| class.dxf_name.eq_ignore_ascii_case(name))
            })
            .cloned()
            .or(own)
        else {
            return;
        };
        if !missing
            .iter()
            .any(|added| added.dxf_name.eq_ignore_ascii_case(&class.dxf_name))
        {
            missing.push(class);
        }
    };
    for entity in document.entities() {
        let own = match entity {
            crate::entities::EntityType::Extended(extended) => match &extended.data {
                crate::entities::ExtendedEntityData::RegisteredClass(data) => Some(
                    crate::classes::DxfClass::new_entity(&data.dxf_name, &data.cpp_class_name),
                ),
                _ => None,
            },
            _ => None,
        };
        check(&[Cow::Borrowed(entity_class_name(entity, document.version))], own);
    }
    for (_, object) in objects_in_handle_order(document) {
        let own = match object {
            crate::objects::ObjectType::RegisteredClass(data) => Some(
                crate::classes::DxfClass::new(&data.dxf_name, &data.cpp_class_name),
            ),
            _ => None,
        };
        check(
            &crate::io::dwg::dwg_stream_writers::object_writer::objects::object_class_names(object),
            own,
        );
    }
    missing
}

/// True when an entity or object the defaults can declare has no class in
/// the table.
fn has_missing_classes(document: &CadDocument) -> bool {
    !missing_classes(document).is_empty()
}

/// Declare the class of every entity and object whose source file never used
/// that class. Such records take their type code from the class table; without
/// an entry they fall back to a fixed or placeholder code (500 for dynamic
/// block records), which readers resolve to another class or drop: an
/// evaluated dynamic block reference then loses its link to the definition,
/// and a MULTILEADER or WIPEOUT drawn into a file that never held one makes
/// AutoCAD refuse to open the drawing.
fn add_missing_classes(document: &mut CadDocument) {
    for mut class in missing_classes(document) {
        class.class_number = 0;
        document.classes.add_or_update(class);
    }
}

mod down_level;
mod records;
mod solid_history;

/// Bring a document into shape for a version older than the one it came from.
///
/// R14 and older expect a VxTable record per viewport. Style dictionaries are
/// removed on down-conversion before the version that introduced their objects.
fn prepare_legacy_document(document: &mut CadDocument) {
    if document.version <= DxfVersion::AC1014 {
        let missing: Vec<_> = document
            .entities()
            .filter_map(|entity| match entity {
                crate::entities::EntityType::Viewport(viewport)
                    if !document
                        .vx_table
                        .iter()
                        .any(|record| record.viewport == viewport.common.handle) =>
                {
                    Some((viewport.common.handle, viewport.is_on()))
                }
                _ => None,
            })
            .collect();
        if !missing.is_empty() && document.vx_table.is_empty() {
            let mut reserved = crate::tables::VxTableRecord::new("");
            reserved.handle = document.allocate_handle();
            reserved.is_xref_reference = true;
            document.vx_table.add_allow_duplicate(reserved);
        }
        for (viewport, is_on) in missing {
            let first = document.header.current_vx_handle.is_null();
            let mut record = crate::tables::VxTableRecord::new(if first { "1" } else { "" });
            record.handle = document.allocate_handle();
            record.viewport = viewport;
            record.is_on = is_on;
            record.is_xref_reference = true;
            if first {
                document.header.current_vx_handle = record.handle;
            }
            document.vx_table.add_allow_duplicate(record);
        }
    }

    // TABLESTYLE is an R2004 object. MLEADERSTYLE is an R2007 object.
    // R2004 saves keep ACAD_MLEADERSTYLE when that class is already declared,
    // in the pre-R2010 record layout. Older saves drop the dictionary and the
    // style object it holds. A same-version DWG can already contain
    // these dictionaries. Removing them would orphan the style handles
    // stored by its entities, including MULTILEADER in R2000 files.
    let same_version = document.dwg_source_version == Some(document.version);
    use crate::objects::ObjectType;
    let keep_mleader_style = document.version >= DxfVersion::AC1018
        && document.classes.get_by_name("MLEADERSTYLE").is_some();
    let root_handle = document.header.named_objects_dict_handle;
    let mut obsolete = Vec::new();
    if let Some(ObjectType::Dictionary(root)) = document.objects.get_mut(&root_handle) {
        root.entries.retain(|(name, handle)| {
            if same_version {
                return true;
            }
            let remove = (name == "ACAD_MLEADERSTYLE"
                && document.version < DxfVersion::AC1021
                && !keep_mleader_style)
                || (name == "ACAD_TABLESTYLE" && document.version < DxfVersion::AC1018);
            if remove {
                obsolete.push(*handle);
            }
            !remove
        });
    }

    let mut removed = Vec::new();
    for handle in obsolete {
        if let Some(ObjectType::Dictionary(dictionary)) = document.objects.remove(&handle) {
            removed.push(handle);
            for (_, child) in dictionary.entries {
                document.objects.remove(&child);
                removed.push(child);
            }
        }
    }
    removed.extend(down_level::drop_suns(document));
    down_level::drop_owned(document, removed);

    // A pre-R2010 MLEADERSTYLE names its record version in ACAD_MLEADERVER
    // xdata (1070 = 2), as AutoCAD and ZWCAD write it. ZWCAD 2025 drops an
    // R2004 style without it as an invalid dictionary entry, and AUDIT then
    // clears CMLEADERSTYLE.
    if document.version < DxfVersion::AC1024 {
        add_mleader_version_xdata(document);
    }
}

/// Application name of the MLEADERSTYLE record version xdata.
const MLEADER_VERSION_APP: &str = "ACAD_MLEADERVER";

fn add_mleader_version_xdata(document: &mut CadDocument) {
    use crate::xdata::{ExtendedDataRecord, XDataValue};
    let styles: Vec<Handle> = document
        .objects
        .iter()
        .filter(|(_, object)| matches!(object, crate::objects::ObjectType::MultiLeaderStyle(_)))
        .map(|(handle, _)| *handle)
        .filter(|handle| {
            document
                .object_xdata
                .get(handle)
                .and_then(|data| data.get_record(MLEADER_VERSION_APP))
                .is_none()
        })
        .collect();
    if styles.is_empty() {
        return;
    }
    if !document.app_ids.contains(MLEADER_VERSION_APP) {
        let mut app = crate::tables::AppId::new(MLEADER_VERSION_APP);
        app.handle = document.allocate_handle();
        document.app_ids.add_missing(app);
    }
    for handle in styles {
        let mut record = ExtendedDataRecord::new(MLEADER_VERSION_APP);
        record.add_value(XDataValue::Integer16(2));
        document
            .object_xdata
            .entry(handle)
            .or_default()
            .add_record(record);
    }
}

// ════════════════════════════════════════════════════════════════════════════
//  Validation
// ════════════════════════════════════════════════════════════════════════════

/// Validate that the document version is supported for DWG writing.
fn validate_version(version: DxfVersion) -> Result<()> {
    match version {
        DxfVersion::Unknown => Err(DxfError::UnsupportedVersion("Unknown version".to_string())),
        _ => Ok(()),
    }
}

/// Build class records from the objects that were actually encoded.
///
/// A zero-version class with no emitted instances is an unloaded declaration,
/// not a live runtime class. Describing it as live leaves class dictionary
/// slots that a database audit has to replace with dummy entries. Fixed object
/// classes remain registered even when their records use fixed type codes.
fn reconciled_classes(
    document: &CadDocument,
    instance_counts: &std::collections::HashMap<i16, i32>,
    counts_complete: bool,
) -> Vec<crate::classes::DxfClass> {
    const FIXED_CLASSES: &[&str] = &[
        "ACDBDICTIONARYWDFLT",
        "DICTIONARYVAR",
        "LAYOUT",
        "ACDBPLACEHOLDER",
        "PLOTSETTINGS",
        "SCALE",
    ];

    document
        .classes
        .iter()
        .cloned()
        .map(|mut class| {
            if let Some(&count) = instance_counts.get(&class.class_number) {
                class.instance_count = count;
                class.was_zombie = false;
            } else if counts_complete {
                class.instance_count = 0;
                if class.dwg_version == 0
                    && class.maintenance_version == 0
                    && !FIXED_CLASSES
                        .iter()
                        .any(|name| class.dxf_name.eq_ignore_ascii_case(name))
                {
                    class.was_zombie = true;
                }
            }
            class
        })
        .collect()
}

fn acds_data<'a>(
    document: &'a CadDocument,
    version: DxfVersion,
    sab_entries: &[(Handle, Vec<u8>)],
) -> std::borrow::Cow<'a, [u8]> {
    let fingerprint = super::sab_fingerprint(
        sab_entries
            .iter()
            .map(|(handle, bytes)| (*handle, bytes.as_slice())),
    );
    if document.dwg_source_version == Some(version) && fingerprint == document.raw_acds_fingerprint
    {
        if let Some(raw) = document.raw_acds_data.as_deref() {
            return std::borrow::Cow::Borrowed(raw.as_slice());
        }
    }
    std::borrow::Cow::Owned(build_acds_prototype(sab_entries))
}

/// Whether the version uses the AC21 (R2007) file format.
///
/// AC1021 uses RS-encoded pages, LZ77 AC21 compression, and CRC-64
/// checksums — distinct from both the AC18 and AC15 formats.
fn uses_ac21_format(version: DxfVersion) -> bool {
    version == DxfVersion::AC1021
}

/// Whether the version uses the AC18 page-based file format.
fn uses_paged_format(version: DxfVersion) -> bool {
    version >= DxfVersion::AC1018
}

/// Prepare the header for writing by synchronizing all handle references
/// from the actual document objects and correcting the handle seed.
///
/// This is critical because after a DWG read-roundtrip, header handle
/// references may be NULL (the header reader for R2007+ doesn't correctly
/// read handles from the three-stream merged format). Without syncing,
/// the header would write NULL handles for table controls and the root
/// dictionary, causing IntelliCAD (and other CAD apps) to report
/// "null object id" for every object.
///
/// A document without EXTMIN/EXTMAX (the 1e20 defaults) gets the computed
/// model-space extents, so that "Zoom Extents" works when the file is first
/// opened; extents the document holds are kept.
fn prepare_header(
    document: &CadDocument,
    handle_map: &[(u64, u32)],
    extents: &Option<crate::types::BoundingBox3D>,
) -> HeaderVariables {
    let mut h = document.header.clone();
    let emitted = |handle: Handle| {
        !handle.is_null() && handle_map.iter().any(|(value, _)| *value == handle.value())
    };

    // ── Sync table control handles from actual table objects ──
    // The tables always have valid handles from initialize_defaults(),
    // but the header might have NULL handles after a DWG read.
    h.block_control_handle = document.block_records.handle();
    h.layer_control_handle = document.layers.handle();
    h.style_control_handle = document.text_styles.handle();
    h.linetype_control_handle = document.line_types.handle();
    h.view_control_handle = document.views.handle();
    h.ucs_control_handle = document.ucss.handle();
    h.vport_control_handle = document.vports.handle();
    h.appid_control_handle = document.app_ids.handle();
    h.dimstyle_control_handle = document.dim_styles.handle();

    // ── Sync root dictionary handle ──
    // Find the root dictionary by scanning document.objects for a
    // Dictionary with owner == NULL. Prefer non-0x0C handles (file's
    // root dict) over the initialize_defaults() one.
    if h.named_objects_dict_handle.is_null() {
        h.named_objects_dict_handle = find_root_dict_handle(&document.objects);
    }
    // Verify the root dict handle actually exists in objects
    if !h.named_objects_dict_handle.is_null()
        && !document.objects.contains_key(&h.named_objects_dict_handle)
    {
        // Handle points to nonexistent object — try to find the real root dict
        h.named_objects_dict_handle = find_root_dict_handle(&document.objects);
    }

    // ── Sync child dictionary handles from root dict entries ──
    // Always overwrite — reader may produce garbage handles.
    // If root dict doesn't have an entry, set handle to NULL.
    let root_dict_entries = match document.objects.get(&h.named_objects_dict_handle) {
        Some(crate::objects::ObjectType::Dictionary(root_dict)) => Some(root_dict),
        _ => None,
    };
    h.acad_group_dict_handle = root_dict_entries
        .and_then(|d| d.get("ACAD_GROUP"))
        .unwrap_or(Handle::NULL);
    h.acad_mlinestyle_dict_handle = root_dict_entries
        .and_then(|d| d.get("ACAD_MLINESTYLE"))
        .unwrap_or(Handle::NULL);
    h.acad_layout_dict_handle = root_dict_entries
        .and_then(|d| d.get("ACAD_LAYOUT"))
        .unwrap_or(Handle::NULL);
    h.acad_plotsettings_dict_handle = root_dict_entries
        .and_then(|d| d.get("ACAD_PLOTSETTINGS"))
        .unwrap_or(Handle::NULL);
    h.acad_plotstylename_dict_handle = root_dict_entries
        .and_then(|d| d.get("ACAD_PLOTSTYLENAME"))
        .unwrap_or(Handle::NULL);
    h.acad_material_dict_handle = root_dict_entries
        .and_then(|d| d.get("ACAD_MATERIAL"))
        .unwrap_or(Handle::NULL);
    h.acad_color_dict_handle = root_dict_entries
        .and_then(|d| d.get("ACAD_COLOR"))
        .unwrap_or(Handle::NULL);
    h.acad_visualstyle_dict_handle = root_dict_entries
        .and_then(|d| d.get("ACAD_VISUALSTYLE"))
        .unwrap_or(Handle::NULL);

    // ── Sync linetype handles by name ──
    if let Some(lt) = document.line_types.get("ByLayer") {
        h.bylayer_linetype_handle = lt.handle;
    }
    if let Some(lt) = document.line_types.get("ByBlock") {
        h.byblock_linetype_handle = lt.handle;
    }
    if let Some(lt) = document.line_types.get("Continuous") {
        h.continuous_linetype_handle = lt.handle;
    }

    // ── Sync model/paper space block handles ──
    if let Some(br) = document.block_records.get("*Model_Space") {
        h.model_space_block_handle = br.handle;
    }
    h.paper_space_block_handle =
        super::dwg_stream_writers::object_writer::paper_space_block_handle(document);

    // ── Sync current style handles (validate against actual objects) ──
    // CLAYER: a DXF names it ($CLAYER) and the handle read with it is null, so
    // resolve the name first; then it must point to an actual layer, else "0".
    if let Some(layer) = document
        .layers
        .iter()
        .find(|l| l.name.eq_ignore_ascii_case(&h.current_layer_name))
    {
        let is_default_name = h.current_layer_name == "0";
        let handle_is_valid_custom = !h.current_layer_handle.is_null()
            && document
                .layers
                .iter()
                .any(|l| l.handle == h.current_layer_handle && l.name != "0");
        if !is_default_name || !handle_is_valid_custom {
            h.current_layer_handle = layer.handle;
        }
    }
    {
        let clayer_valid = !h.current_layer_handle.is_null()
            && document
                .layers
                .iter()
                .any(|l| l.handle == h.current_layer_handle);
        if !clayer_valid {
            if let Some(layer) = document.layers.get("0") {
                h.current_layer_handle = layer.handle;
            }
        }
    }

    // ── Current text and dimension styles by name ──
    // A DXF names them ($TEXTSTYLE, $DIMSTYLE); the handles read with it need not be those styles' handles
    // in this document, and the DWG stores only handles, so AutoCAD opened the drawing with Standard current.
    // Ported from CADCraft's DWG bridge (storytold/cadcraft #1051, #1650; MIT OR Apache-2.0).
    if let Some(s) = document
        .text_styles
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(&h.current_text_style_name))
    {
        let is_default_name = h.current_text_style_name.eq_ignore_ascii_case("Standard");
        let handle_is_valid_custom = !h.current_text_style_handle.is_null()
            && document.text_styles.iter().any(|t| {
                t.handle == h.current_text_style_handle && !t.name.eq_ignore_ascii_case("Standard")
            });
        if !is_default_name || !handle_is_valid_custom {
            h.current_text_style_handle = s.handle;
        }
    }
    if let Some(s) = document
        .dim_styles
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(&h.current_dimstyle_name))
    {
        let is_default_name = h.current_dimstyle_name.eq_ignore_ascii_case("Standard");
        let handle_is_valid_custom = !h.current_dimstyle_handle.is_null()
            && document.dim_styles.iter().any(|d| {
                d.handle == h.current_dimstyle_handle && !d.name.eq_ignore_ascii_case("Standard")
            });
        if !is_default_name || !handle_is_valid_custom {
            h.current_dimstyle_handle = s.handle;
        }
    }
    // The current linetype and multiline style ($CELTYPE, $CMLSTYLE) in the same way.
    if let Some(lt) = document
        .line_types
        .iter()
        .find(|lt| lt.name.eq_ignore_ascii_case(&h.current_linetype_name))
    {
        let is_default_name = h.current_linetype_name.eq_ignore_ascii_case("ByLayer");
        let handle_is_valid_custom = !h.current_linetype_handle.is_null()
            && document.line_types.iter().any(|t| {
                t.handle == h.current_linetype_handle && !t.name.eq_ignore_ascii_case("ByLayer")
            });
        if !is_default_name || !handle_is_valid_custom {
            h.current_linetype_handle = lt.handle;
        }
    }
    // A handle that names no style gets Standard's below.
    if !h.multiline_style.eq_ignore_ascii_case("Standard") {
        let named = document
            .objects
            .values()
            .filter_map(|object| match object {
                crate::objects::ObjectType::MLineStyle(s)
                    if s.name.eq_ignore_ascii_case(&h.multiline_style) && !s.handle.is_null() =>
                {
                    Some(s.handle)
                }
                _ => None,
            })
            .min_by_key(|handle| handle.value());
        if let Some(handle) = named {
            h.current_multiline_style_handle = handle;
        }
    }

    // The header reader can produce garbage (multi-byte) handle values
    // when the bit stream is misaligned.  Unconditionally sync every
    // "current style" handle so that garbage values are overwritten
    // with valid handles from the document model.
    {
        let text_valid = !h.current_text_style_handle.is_null()
            && document
                .text_styles
                .iter()
                .any(|s| s.handle == h.current_text_style_handle);
        if !text_valid {
            h.current_text_style_handle = document
                .text_styles
                .get("Standard")
                .map(|s| s.handle)
                .unwrap_or(Handle::NULL);
        }
    }
    {
        let ds_valid = !h.current_dimstyle_handle.is_null()
            && document
                .dim_styles
                .iter()
                .any(|ds| ds.handle == h.current_dimstyle_handle);
        if !ds_valid {
            h.current_dimstyle_handle = document
                .dim_styles
                .get("Standard")
                .map(|ds| ds.handle)
                .unwrap_or(Handle::NULL);
        }
    }
    {
        let lt_valid = !h.current_linetype_handle.is_null()
            && document
                .line_types
                .iter()
                .any(|lt| lt.handle == h.current_linetype_handle);
        if !lt_valid {
            h.current_linetype_handle = h.bylayer_linetype_handle;
        }
    }
    {
        let mls_valid = !h.current_multiline_style_handle.is_null()
            && document.objects.iter().any(|(_, obj)| {
                if let crate::objects::ObjectType::MLineStyle(mls) = obj {
                    mls.handle == h.current_multiline_style_handle
                } else {
                    false
                }
            });
        if !mls_valid {
            let dictionary_standard = document
                .objects
                .get(&h.acad_mlinestyle_dict_handle)
                .and_then(|object| match object {
                    crate::objects::ObjectType::Dictionary(dictionary) => {
                        dictionary.get("Standard")
                    }
                    _ => None,
                })
                .filter(|handle| {
                    matches!(
                        document.objects.get(handle),
                        Some(crate::objects::ObjectType::MLineStyle(style))
                            if style.handle == *handle
                    )
                });

            h.current_multiline_style_handle = dictionary_standard
                .or_else(|| {
                    document
                        .objects
                        .values()
                        .filter_map(|object| match object {
                            crate::objects::ObjectType::MLineStyle(style)
                                if style.name.eq_ignore_ascii_case("Standard")
                                    && !style.handle.is_null() =>
                            {
                                Some(style.handle)
                            }
                            _ => None,
                        })
                        .min_by_key(|handle| handle.value())
                })
                .unwrap_or(Handle::NULL);
        }
    }

    // CPSNID names a plot style placeholder; when it isn't written, new
    // objects go back to ByLayer rather than pointing at nothing.
    if h.current_plotstyle_type == 3 && !emitted(h.current_plotstyle_handle) {
        h.current_plotstyle_handle = Handle::NULL;
        h.current_plotstyle_type = 0;
    }

    // R2007+: current_material_handle — validate against emitted objects.
    // Unsupported raw materials may be dropped during a version conversion.
    {
        if !emitted(h.current_material_handle) {
            h.current_material_handle = Handle::NULL;
        }
    }

    // dim_text_style_handle — DXF names the style, a DWG stores its handle.
    // A null or dangling handle selects the style the name gives; when that
    // names nothing, fall back to Standard.
    {
        let dts_valid = !h.dim_text_style_handle.is_null()
            && document
                .text_styles
                .iter()
                .any(|s| s.handle == h.dim_text_style_handle);
        if !dts_valid {
            h.dim_text_style_handle = document
                .text_styles
                .get(&h.dim_text_style_name)
                .or_else(|| document.text_styles.get("Standard"))
                .map(|s| s.handle)
                .unwrap_or(Handle::NULL);
        }
    }

    // UCS ortho ref handles — validate against UCS table
    {
        let ucs_valid = |handle: Handle| -> bool {
            handle.is_null() || document.ucss.iter().any(|u| u.handle == handle)
        };
        if !ucs_valid(h.paper_ucs_ortho_ref) {
            h.paper_ucs_ortho_ref = Handle::NULL;
        }
        if !ucs_valid(h.ucs_ortho_ref) {
            h.ucs_ortho_ref = Handle::NULL;
        }
    }

    // ── Current named UCS (UCSNAME) from its name ──
    // The document keeps the model and paper space UCS by name ($UCSNAME,
    // $PUCSNAME); a DWG stores the UCS record's handle, null when unnamed.
    {
        let named_ucs = |name: &str| -> Handle {
            if name.is_empty() {
                return Handle::NULL;
            }
            document
                .ucss
                .get(name)
                .map(|u| u.handle)
                .unwrap_or(Handle::NULL)
        };
        h.model_space_ucs_handle = named_ucs(&h.model_space_ucs_name);
        h.paper_space_ucs_handle = named_ucs(&h.paper_space_ucs_name);
    }

    // ── Resolve and validate dim linetype handles against actual linetypes ──
    // DXF names them and a DWG stores their handles, so a null or dangling
    // handle takes the handle of the linetype the name gives.
    {
        let names = [
            h.dim_linetype_name.clone(),
            h.dim_linetype1_name.clone(),
            h.dim_linetype2_name.clone(),
        ];
        for (handle, name) in [
            (&mut h.dim_linetype_handle, &names[0]),
            (&mut h.dim_linetype1_handle, &names[1]),
            (&mut h.dim_linetype2_handle, &names[2]),
        ] {
            let valid =
                !handle.is_null() && document.line_types.iter().any(|lt| lt.handle == *handle);
            if !valid {
                *handle = document
                    .line_types
                    .get(name)
                    .map(|lt| lt.handle)
                    .unwrap_or(Handle::NULL);
            }
        }
    }

    // DIMBLK / DIMBLK1 / DIMBLK2 / DIMLDRBLK. DXF stores the names; a DWG
    // stores the block handles. A null handle is the default closed-filled arrow.
    // A name such as ArchTick selects the block _ArchTick, and a handle that
    // names no block is cleared.
    crate::document::apply_dimension_arrow_header(&document.block_records, &mut h);

    // ── Correct HANDSEED ──
    let max_handle = handle_map.iter().map(|&(ha, _)| ha).max().unwrap_or(0);
    if h.handle_seed <= max_handle {
        h.handle_seed = max_handle + 1;
    }

    // ── Update model-space extents ──
    // Extents the document already holds (read from a file, or set by the
    // caller) are kept: EXTMIN/EXTMAX are what the authoring application last
    // computed, and the entity bounding boxes are no substitute (an XLINE or
    // RAY is unbounded, and block references are boxed by their insertion
    // point). Only a document without extents gets the computed ones.
    let (min, max) = (h.model_space_extents_min, h.model_space_extents_max);
    let has_extents = [min.x, min.y, min.z, max.x, max.y, max.z]
        .iter()
        .all(|c| c.is_finite() && c.abs() < 1e20)
        && min.x <= max.x
        && min.y <= max.y
        && min.z <= max.z;
    if let Some(ref ext) = extents {
        if !has_extents {
            h.model_space_extents_min = ext.min;
            h.model_space_extents_max = ext.max;
        }
    }

    h
}

/// Find the root dictionary handle by scanning the objects map.
///
/// The root dictionary is a Dictionary with `owner == Handle::NULL`.
/// If multiple candidates exist (e.g., from `initialize_defaults` and
/// from file data), prefer the one with more entries (the file's root dict).
fn find_root_dict_handle(
    objects: &std::collections::HashMap<Handle, crate::objects::ObjectType>,
) -> Handle {
    use crate::objects::ObjectType;

    let mut best_handle = Handle::NULL;
    let mut best_entry_count = 0usize;

    #[expect(clippy::iter_over_hash_type, reason = "a tie goes to the highest handle")]
    for (handle, obj) in objects {
        if let ObjectType::Dictionary(dict) = obj {
            if dict.owner.is_null() {
                // Prefer the dictionary with more entries (richer = file's root dict);
                // on tie, prefer higher handle (likely from file, not initialize_defaults)
                if dict.entries.len() > best_entry_count
                    || (dict.entries.len() == best_entry_count
                        && handle.value() > best_handle.value())
                {
                    best_handle = *handle;
                    best_entry_count = dict.entries.len();
                }
            }
        }
    }

    best_handle
}

// ════════════════════════════════════════════════════════════════════════════
//  AC15 format (R13/R14/R2000) — linear file layout
// ════════════════════════════════════════════════════════════════════════════

fn write_ac15<W: Write + Seek>(
    output: &mut W,
    document: &CadDocument,
    version: DxfVersion,
) -> Result<()> {
    let mut fhw = DwgFileHeaderWriterAC15::new(version);
    // New documents do not carry source maintenance metadata. AC15 files use
    // the established R2000-era default rather than zero, which strict
    // readers reject in the file header.
    fhw.set_maintenance_version(if document.maintenance_version == 0 {
        15
    } else {
        document.maintenance_version
    });
    fhw.set_code_page(crate::io::dxf::code_page::dwg_code_page_index(
        &document.header.code_page,
    ));

    // ── Phase 1: Compute objects FIRST to get handle map ──
    let objects_started = web_time::Instant::now();
    let obj_writer = DwgObjectWriter::new(document)?;
    let (
        obj_data,
        handle_map_u32,
        extents,
        _sab_entries,
        class_instance_counts,
        class_counts_complete,
    ) = obj_writer.write_with_class_metadata();
    if std::env::var_os("PERF").is_some() {
        diagnostic!(
            "[perf] dwg-write objects={:.1}ms bytes={} handles={} format=ac15",
            objects_started.elapsed().as_secs_f64() * 1000.0,
            obj_data.len(),
            handle_map_u32.len(),
        );
    }

    // ── Phase 2: Prepare header (sync handles + correct HANDSEED) ──
    let corrected_header = prepare_header(document, &handle_map_u32, &extents);

    // ── Section: Header (uses synced + corrected header) ──
    let maint = document.maintenance_version;
    let header_encoding = crate::io::dxf::code_page::encoding_from_dwg_code_page(
        crate::io::dxf::code_page::dwg_code_page_index(&document.header.code_page),
    );
    let header_data = header_writer::write_header_with_encoding(
        version,
        &corrected_header,
        maint,
        header_encoding,
    );
    fhw.add_section(section_names::HEADER, header_data);

    // ── Section: Classes ──
    let classes = reconciled_classes(document, &class_instance_counts, class_counts_complete);
    let classes_data =
        classes_writer::write_classes_with_encoding(version, &classes, maint, header_encoding);
    fhw.add_section(section_names::CLASSES, classes_data);

    // ── Section: AcDbObjects (pre-computed) ──
    fhw.add_section(section_names::ACDB_OBJECTS, obj_data);

    // ── Section: ObjFreeSpace ──
    let obj_free_space = build_obj_free_space(version, document, handle_map_u32.len());
    fhw.add_section(section_names::OBJ_FREE_SPACE, obj_free_space);

    // ── Section: Template ──
    let template = template_section(document)?;
    fhw.add_section(section_names::TEMPLATE, template);

    // ── Section: AuxHeader (uses corrected HANDSEED) ──
    let aux_data = aux_header_writer::write_aux_header(version, &corrected_header);
    fhw.add_section(section_names::AUX_HEADER, aux_data);

    // ── Section: Handles (must be last — needs objects offset) ──
    let section_offset = fhw.handle_section_offset() as i32;
    let handle_map_i64: Vec<(u64, i64)> =
        handle_map_u32.iter().map(|&(h, o)| (h, o as i64)).collect();
    let handles_data = handle_writer::write_handles(&handle_map_i64, section_offset);
    fhw.add_section(section_names::HANDLES, handles_data);

    // ── Section: Preview ──
    // Preview is the last section, so its file offset is known now; the
    // container's image `start` fields are absolute file offsets relative to it.
    let preview_base = fhw.pending_section_offset() as u64;
    let preview_data =
        crate::io::dwg::preview::build_preview(document.preview.as_ref(), preview_base);
    fhw.add_section(section_names::PREVIEW, preview_data);

    // ── Write final file ──
    fhw.write_file(output)?;

    Ok(())
}

// ════════════════════════════════════════════════════════════════════════════
//  AC18 format (R2004/R2010/R2013/R2018) — page-based with LZ77
// ════════════════════════════════════════════════════════════════════════════

fn write_ac18<W: Write + Seek>(
    output: &mut W,
    document: &CadDocument,
    version: DxfVersion,
) -> Result<()> {
    // The maintenance-release version must match the value the AuxHeader
    // writes AND the file-header metadata byte, because readers gate the
    // R2010+ per-section "extra RL" (which locates the header/classes string
    // stream) on `maintenance_version > 3`. A fresh document defaults to 0,
    // which for R2013 (AC1027) omits that RL and makes the header string
    // stream unreadable in ACAD/TrueView. Use the canonical per-version
    // value so R2013 files are always well-formed.
    let maint = aux_header_writer::dwg_maintenance_version(version) as u8;

    // AC18 writer reserves 0x100 bytes at file start for metadata
    let mut fhw = DwgFileHeaderWriterAC18::new(version, maint, output)?;
    fhw.set_code_page(crate::io::dxf::code_page::dwg_code_page_index(
        &document.header.code_page,
    ));

    // R2004+ default page size for most sections
    const PAGE_SIZE: usize = 0x7400;
    // Smaller page for metadata-style sections
    const SMALL_PAGE: usize = 0x80;

    // ── Phase 1: Compute objects FIRST to get handle map ──
    let objects_started = web_time::Instant::now();
    let obj_writer = DwgObjectWriter::new(document)?;
    let (
        obj_data,
        handle_map_u32,
        extents,
        sab_entries,
        class_instance_counts,
        class_counts_complete,
    ) = obj_writer.write_with_class_metadata();
    if std::env::var_os("PERF").is_some() {
        diagnostic!(
            "[perf] dwg-write objects={:.1}ms bytes={} handles={} format=ac18",
            objects_started.elapsed().as_secs_f64() * 1000.0,
            obj_data.len(),
            handle_map_u32.len(),
        );
    }

    // ── Phase 2: Prepare header (sync handles + correct HANDSEED) ──
    let corrected_header = prepare_header(document, &handle_map_u32, &extents);

    // ── Section: Header (uses synced + corrected header) ──
    let header_encoding = crate::io::dxf::code_page::encoding_from_dwg_code_page(
        crate::io::dxf::code_page::dwg_code_page_index(&document.header.code_page),
    );
    let header_data = header_writer::write_header_with_encoding(
        version,
        &corrected_header,
        maint,
        header_encoding,
    );
    fhw.add_section(output, section_names::HEADER, &header_data, true, PAGE_SIZE)?;

    // ── Section: Classes ──
    let classes = reconciled_classes(document, &class_instance_counts, class_counts_complete);
    let classes_data =
        classes_writer::write_classes_with_encoding(version, &classes, maint, header_encoding);
    fhw.add_section(
        output,
        section_names::CLASSES,
        &classes_data,
        true,
        PAGE_SIZE,
    )?;

    // ── Section: SummaryInfo ──
    let summary_data =
        build_summary_info(version, &document.summary_info, summary_encoding(document));
    fhw.add_section(
        output,
        section_names::SUMMARY_INFO,
        &summary_data,
        false,
        0x100,
    )?;

    // ── Section: Preview ──
    // The image `start` fields are absolute file offsets, so the preview page's
    // data position must be known BEFORE building the container (the ODA page
    // checksum covers the final bytes — patching offsets afterward would break
    // it). `add_section` aligns via `write_magic_number` (pads by `pos % 0x20`)
    // then writes a 0x20 page header; the header's preview seeker points at
    // `page + 0x20`, which is where the container lands.
    let cur = output.stream_position()?;
    let preview_base = (cur + cur % 0x20) + 0x20;
    let preview_data =
        crate::io::dwg::preview::build_preview(document.preview.as_ref(), preview_base);
    // Keep the whole preview in one contiguous page (a split would scatter the
    // container across page headers): a decompressed size ≥ its length, rounded
    // up to a 0x20 multiple so the uncompressed page needs no compression pad.
    let preview_page = ((preview_data.len() + 0x1F) & !0x1F).max(0x20);
    fhw.add_section(
        output,
        section_names::PREVIEW,
        &preview_data,
        false,
        preview_page,
    )?;

    // ── Section: VBAProject ──
    if let Some(vba) = super::vba_project::write(document) {
        // One page as far as the reader takes it, sized as AutoCAD does:
        // the project plus 0x80 (the section itself is 20 bytes longer).
        let page = (vba.len() - 20 + 0x80)
            .next_multiple_of(0x20)
            .min(MAX_DATA_PAGE_SIZE);
        fhw.add_section(output, section_names::VBA_PROJECT, &vba, false, page)?;
    }

    // ── Section: AppInfo ──
    let app_info_data = app_info_writer::write_app_info(version);
    fhw.add_section(
        output,
        section_names::APP_INFO,
        &app_info_data,
        false,
        // One page, as AutoCAD writes it (0x180..0x300).
        app_info_data.len().max(1).next_multiple_of(SMALL_PAGE),
    )?;

    // ── Section: FileDepList ──
    let file_dep_data = build_file_dep_list(document)?;
    fhw.add_section(
        output,
        section_names::FILE_DEP_LIST,
        &file_dep_data,
        false,
        // One page, as AutoCAD and AppInfo above (#1629).
        file_dep_data.len().max(1).next_multiple_of(SMALL_PAGE),
    )?;

    // ── Section: RevHistory ──
    let rev_history_data = build_rev_history();
    fhw.add_section(
        output,
        section_names::REV_HISTORY,
        &rev_history_data,
        true,
        PAGE_SIZE,
    )?;

    // ── Section: AuxHeader (uses corrected HANDSEED) ──
    let aux_data = aux_header_writer::write_aux_header(version, &corrected_header);
    fhw.add_section(
        output,
        section_names::AUX_HEADER,
        &aux_data,
        true,
        PAGE_SIZE,
    )?;

    // ── Section: AcDbObjects (pre-computed) ──
    fhw.add_section(
        output,
        section_names::ACDB_OBJECTS,
        &obj_data,
        true,
        PAGE_SIZE,
    )?;

    // ── Section: AcDsPrototype_1b (AC1027+ ACIS SAB storage) ──
    if !sab_entries.is_empty()
        || (document.dwg_source_version == Some(version) && document.raw_acds_data.is_some())
    {
        let acds_data = acds_data(document, version, &sab_entries);
        fhw.add_section(
            output,
            section_names::ACDS_PROTOTYPE,
            &acds_data,
            true,
            PAGE_SIZE,
        )?;
    }

    // ── Section: ObjFreeSpace ──
    let obj_free_space = build_obj_free_space(version, document, handle_map_u32.len());
    fhw.add_section(
        output,
        section_names::OBJ_FREE_SPACE,
        &obj_free_space,
        true,
        PAGE_SIZE,
    )?;

    // ── Section: Template ──
    let template = template_section(document)?;
    fhw.add_section(output, section_names::TEMPLATE, &template, true, PAGE_SIZE)?;

    // ── Section: Handles (last — needs objects data) ──
    let section_offset = fhw.handle_section_offset() as i32;
    let handle_map_i64: Vec<(u64, i64)> =
        handle_map_u32.iter().map(|&(h, o)| (h, o as i64)).collect();
    let handles_data = handle_writer::write_handles(&handle_map_i64, section_offset);
    fhw.add_section(
        output,
        section_names::HANDLES,
        &handles_data,
        true,
        PAGE_SIZE,
    )?;

    // ── Write file header, section map, and page map ──
    fhw.write_file(output)?;

    Ok(())
}

// ════════════════════════════════════════════════════════════════════════════
//  AC21 format (R2007) — RS-encoded pages with LZ77 AC21 compression
// ════════════════════════════════════════════════════════════════════════════

fn write_ac21<W: Write + Seek>(
    output: &mut W,
    document: &CadDocument,
    version: DxfVersion,
) -> Result<()> {
    write_ac21_impl(output, document, version, false)
}

fn write_ac21_impl<W: Write + Seek>(
    output: &mut W,
    document: &CadDocument,
    version: DxfVersion,
    skip_lz77: bool,
) -> Result<()> {
    // AC21 writer reserves 0x480 bytes at file start (0x80 metadata + 0x400 file header)
    let mut fhw = DwgFileHeaderWriterAC21::new(version, output)?;
    // Readers use the AC1021 maintenance release to infer defaults such as
    // MSLTSCALE when no explicit dictionary variable exists. Zero is valid.
    if document.dwg_source_version == Some(version) {
        fhw.maintenance_version = document.maintenance_version;
    }
    let maint = fhw.maintenance_version;
    fhw.code_page = crate::io::dxf::code_page::dwg_code_page_index(&document.header.code_page);
    fhw.skip_lz77 = skip_lz77;

    // ── Phase 1: Compute objects FIRST to get handle map ──
    let objects_started = web_time::Instant::now();
    let obj_writer = DwgObjectWriter::new(document)?;
    let (
        obj_data,
        handle_map_u32,
        extents,
        sab_entries,
        class_instance_counts,
        class_counts_complete,
    ) = obj_writer.write_with_class_metadata();
    if std::env::var_os("PERF").is_some() {
        diagnostic!(
            "[perf] dwg-write objects={:.1}ms bytes={} handles={} format=ac21",
            objects_started.elapsed().as_secs_f64() * 1000.0,
            obj_data.len(),
            handle_map_u32.len(),
        );
    }

    // ── Phase 2: Prepare header (sync handles + correct HANDSEED) ──
    let corrected_header = prepare_header(document, &handle_map_u32, &extents);

    // ── Sections in spec §5.1 stream order ──
    // AC21 add_section looks up encoding/encryption/page_size automatically
    // from ac21_section_info, so no page_size or compressed flag needed.

    // SummaryInfo
    let summary_data =
        build_summary_info(version, &document.summary_info, summary_encoding(document));
    fhw.add_section(output, section_names::SUMMARY_INFO, &summary_data)?;

    // Preview
    // AC21 encoding=1 stores contiguous data followed by RS parity. The preview
    // stays in one page, so its image offsets address the data at this position.
    // Compute them before encoding, since the page CRC covers the final bytes.
    let preview_base = output.stream_position()?;
    let preview_data =
        crate::io::dwg::preview::build_preview(document.preview.as_ref(), preview_base);
    fhw.add_section(output, section_names::PREVIEW, &preview_data)?;

    // VBAProject
    if let Some(vba) = super::vba_project::write(document) {
        fhw.add_section(output, section_names::VBA_PROJECT, &vba)?;
    }

    // AppInfo
    let app_info_data = app_info_writer::write_app_info(version);
    fhw.add_section(output, section_names::APP_INFO, &app_info_data)?;

    // FileDepList
    let file_dep_data = build_file_dep_list(document)?;
    fhw.add_section(output, section_names::FILE_DEP_LIST, &file_dep_data)?;

    // RevHistory
    let rev_history_data = build_rev_history();
    fhw.add_section(output, section_names::REV_HISTORY, &rev_history_data)?;

    // AcDbObjects (pre-computed)
    fhw.add_section(output, section_names::ACDB_OBJECTS, &obj_data)?;

    // AcDsPrototype_1b (AC1027+ ACIS SAB storage)
    if !sab_entries.is_empty()
        || (document.dwg_source_version == Some(version) && document.raw_acds_data.is_some())
    {
        let acds_data = acds_data(document, version, &sab_entries);
        fhw.add_section(output, section_names::ACDS_PROTOTYPE, &acds_data)?;
    }

    // ObjFreeSpace
    let obj_free_space = build_obj_free_space(version, document, handle_map_u32.len());
    fhw.add_section(output, section_names::OBJ_FREE_SPACE, &obj_free_space)?;

    // Template
    let template = template_section(document)?;
    fhw.add_section(output, section_names::TEMPLATE, &template)?;

    // Handles (needs objects data for offsets)
    let section_offset = fhw.handle_section_offset() as i32;
    let handle_map_i64: Vec<(u64, i64)> =
        handle_map_u32.iter().map(|&(h, o)| (h, o as i64)).collect();
    let handles_data = handle_writer::write_handles(&handle_map_i64, section_offset);
    fhw.add_section(output, section_names::HANDLES, &handles_data)?;

    // Classes
    let classes = reconciled_classes(document, &class_instance_counts, class_counts_complete);
    let header_encoding = crate::io::dxf::code_page::encoding_from_dwg_code_page(
        crate::io::dxf::code_page::dwg_code_page_index(&document.header.code_page),
    );
    let classes_data =
        classes_writer::write_classes_with_encoding(version, &classes, maint, header_encoding);
    fhw.add_section(output, section_names::CLASSES, &classes_data)?;

    // AuxHeader (uses corrected HANDSEED)
    let aux_data = aux_header_writer::write_aux_header_with_release(
        version,
        &corrected_header,
        i16::from(maint),
    );
    fhw.add_section(output, section_names::AUX_HEADER, &aux_data)?;

    // Header (uses corrected HANDSEED)
    let header_data = header_writer::write_header_with_encoding(
        version,
        &corrected_header,
        maint,
        header_encoding,
    );
    fhw.add_section(output, section_names::HEADER, &header_data)?;

    // ── Finalize: section map, page map, file header, metadata ──
    fhw.write_file(output)?;

    Ok(())
}

// ════════════════════════════════════════════════════════════════════════════
//  Section data builders for simple/metadata sections
// ════════════════════════════════════════════════════════════════════════════

/// Build ObjFreeSpace section data.
///
/// Contains approximate object count and a fixed data template.
/// Matches the reference `writeObjFreeSpace`.
fn build_obj_free_space(
    version: DxfVersion,
    _document: &CadDocument, // future: use TDUPDATE
    handle_count: usize,
) -> Vec<u8> {
    // R2004+: 64-bit fields, 8 + 8 + 8 + 1 + 4 × 16 = 89 bytes.
    if version >= DxfVersion::AC1018 {
        let mut data = Vec::with_capacity(89);
        data.extend_from_slice(&0u64.to_le_bytes());
        data.extend_from_slice(&(handle_count as u64).to_le_bytes());
        data.extend_from_slice(&0u64.to_le_bytes()); // Julian date
        data.push(4);
        for v in [0x32u64, 0x64, 0x200, 0xFFFF_FFFF] {
            data.extend_from_slice(&v.to_le_bytes());
            data.extend_from_slice(&0u64.to_le_bytes());
        }
        return data;
    }

    let mut data = Vec::with_capacity(64);

    // Int32: 0
    data.extend_from_slice(&0i32.to_le_bytes());
    // UInt32: approximate number of objects (handles)
    data.extend_from_slice(&(handle_count as u32).to_le_bytes());

    // Julian datetime (8 bytes)
    // For simplicity, write zeros (ODA-compatible)
    data.extend_from_slice(&0i32.to_le_bytes()); // jdate
    data.extend_from_slice(&0i32.to_le_bytes()); // milli

    // UInt32: offset of objects section (0 for paged format)
    data.extend_from_slice(&0u32.to_le_bytes());

    // UInt8: number of 64-bit values that follow (ODA writes 4)
    data.push(4);
    // 4 × (u32 + u32) = 4 × 8 bytes of fixed ODA values
    data.extend_from_slice(&0x00000032u32.to_le_bytes());
    data.extend_from_slice(&0x00000000u32.to_le_bytes());
    data.extend_from_slice(&0x00000064u32.to_le_bytes());
    data.extend_from_slice(&0x00000000u32.to_le_bytes());
    data.extend_from_slice(&0x00000200u32.to_le_bytes());
    data.extend_from_slice(&0x00000000u32.to_le_bytes());
    data.extend_from_slice(&0xFFFFFFFFu32.to_le_bytes());
    data.extend_from_slice(&0x00000000u32.to_le_bytes());

    data
}

/// The Template section of `document`: its description (UTF-16 from AC1021,
/// the drawing's code page before) and MEASUREMENT.
fn template_section(document: &CadDocument) -> Result<Vec<u8>> {
    let text = &document.header.template_description;
    let (description, width) = if document.version >= DxfVersion::AC1021 {
        (text.encode_utf16().flat_map(u16::to_le_bytes).collect(), 2)
    } else {
        let encoding = summary_encoding(document);
        (crate::io::dxf::code_page::encode_legacy_string(text, encoding), 1)
    };
    build_template(&description, width, document.header.measurement)
}

/// Build Template section data.
///
/// Contains a two-byte description length (in characters of `width` bytes),
/// the encoded description, and the two-byte MEASUREMENT value.
fn build_template(description: &[u8], width: usize, measurement: i16) -> Result<Vec<u8>> {
    let description_len = i16::try_from(description.len() / width)
        .map_err(|_out_of_range| DxfError::InvalidFormat("Template description is too long".into()))?;
    if !matches!(measurement, 0 | 1) {
        return Err(DxfError::InvalidFormat(format!(
            "Invalid MEASUREMENT value: {measurement}"
        )));
    }

    let mut data = Vec::with_capacity(description.len() + 4);
    data.extend_from_slice(&description_len.to_le_bytes());
    data.extend_from_slice(description);
    data.extend_from_slice(&measurement.to_le_bytes());
    Ok(data)
}

fn summary_encoding(document: &CadDocument) -> crate::io::dxf::code_page::LegacyEncoding {
    crate::io::dxf::code_page::encoding_from_dwg_code_page(
        crate::io::dxf::code_page::dwg_code_page_index(&document.header.code_page),
    )
}

///
/// Writes empty summary info fields (all empty strings).
///
/// **AC1018 (R2004)**: Windows-1252 (ANSI) strings.
///   Format: UInt16(byte_count_incl_null) + bytes + null.
///   Empty → UInt16(1) + 0x00 = 3 bytes.
///
/// **AC1021 (R2007)**: UTF-16LE strings.
///   Format: UInt16(char_count_incl_null) + UTF-16LE chars.
///   Empty → UInt16(1) + 0x00 0x00 = 4 bytes.
fn build_summary_info(
    version: DxfVersion,
    info: &SummaryInfo,
    encoding: crate::io::dxf::code_page::LegacyEncoding,
) -> Vec<u8> {
    let mut data = Vec::with_capacity(128);
    let is_utf16 = version >= DxfVersion::AC1021;

    // The UInt16 count includes the terminating null; longer text is cut.
    let push_text = |data: &mut Vec<u8>, text: &str| {
        if is_utf16 {
            let units: Vec<u16> = text.encode_utf16().take(u16::MAX as usize - 1).collect();
            data.extend_from_slice(&(units.len() as u16 + 1).to_le_bytes());
            for unit in units {
                data.extend_from_slice(&unit.to_le_bytes());
            }
            // UTF-16LE null terminator: 2 bytes
            data.extend_from_slice(&[0, 0]);
        } else {
            let mut bytes = crate::io::dxf::code_page::encode_legacy_string(text, encoding);
            bytes.truncate(u16::MAX as usize - 1);
            data.extend_from_slice(&(bytes.len() as u16 + 1).to_le_bytes());
            data.extend_from_slice(&bytes);
            // ANSI null terminator: 1 byte
            data.push(0);
        }
    };

    for text in [
        &info.title,
        &info.subject,
        &info.author,
        &info.keywords,
        &info.comments,
        &info.last_saved_by,
        &info.revision_number,
        &info.hyperlink_base,
    ] {
        push_text(&mut data, text);
    }

    // Total editing time: 2 × Int32 (zeros)
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&0i32.to_le_bytes());

    // Created date: 8 bytes (zeros)
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&0i32.to_le_bytes());

    // Modified date: 8 bytes (zeros)
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&0i32.to_le_bytes());

    // Custom properties: Int16 count, then name/value string pairs
    let properties: Vec<&(String, String)> = info
        .custom_properties
        .iter()
        .filter(|(name, value)| !(name.is_empty() && value.is_empty()))
        .take(u16::MAX as usize)
        .collect();
    data.extend_from_slice(&(properties.len() as u16).to_le_bytes());
    for (name, value) in properties {
        push_text(&mut data, name);
        push_text(&mut data, value);
    }

    // 2 × Int32 (trailing zeros)
    data.extend_from_slice(&0i32.to_le_bytes());
    data.extend_from_slice(&0i32.to_le_bytes());

    data
}

/// Build typed FileDepList section data (AC18+ only).
fn build_file_dep_list(document: &CadDocument) -> Result<Vec<u8>> {
    super::file_dependencies::write(
        &document.file_dependencies,
        document.version,
        summary_encoding(document),
    )
}

/// Build RevHistory section data (AC18+ only).
///
/// Empty revision history (3 × Int32 zeros).
fn build_rev_history() -> Vec<u8> {
    let mut data = Vec::with_capacity(16);
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&1u32.to_le_bytes()); // revision counter
    data.extend_from_slice(&0u32.to_le_bytes());
    data
}

/// Build AcDsPrototype_1b section data (AC1027+ only).
///
/// This section stores SAB binary ACIS data for 3DSOLID, REGION, and BODY
/// entities in R2013+ DWG files.  The entity stream writes `acis_empty=true`
/// and the actual SAB data lives here, linked by entity handle.
///
/// ## Binary format (reverse-engineered from IntelliCAD-saved reference files)
///
/// The section consists of a 128-byte "jard" header followed by 7 segments:
///
/// | Segment   | ID | Description                                   |
/// |-----------|----|-----------------------------------------------|
/// | `_data_`  | 2  | SAB binary data records (one per entity)      |
/// | `_data_`  | 3  | Thumbnail data table (empty, boilerplate)     |
/// | `datidx`  | 4  | Data index                                    |
/// | `schdat`  | 5  | Schema column definitions                     |
/// | `schidx`  | 6  | Schema index + schema names                   |
/// | `search`  | 7  | Handle-based search/lookup index              |
/// | `segidx`  | 1  | Segment index (offsets of all other segments)  |
///
/// Each segment has a 48-byte header:
///   `marker[8] + id[4] + pad[4] + size[8] + records[8] + meta[8] + fill[8]`
///
/// Segments are padded with 0x70 bytes to 16-byte alignment.
fn build_acds_prototype(sab_entries: &[(Handle, Vec<u8>)]) -> Vec<u8> {
    if sab_entries.is_empty() {
        return Vec::new();
    }

    // ── Segment 1: _data_ id=2 (SAB data records, one per ACIS entity) ──
    let data2 = build_acds_data2_segment(sab_entries);

    // ── Segment 2: _data_ id=3 (thumbnail, empty boilerplate) ─────
    #[rustfmt::skip]
    let data3: &[u8] = &[
        0xAC, 0xD5, 0x5F, 0x64, 0x61, 0x74, 0x61, 0x5F, // marker "_data_"
        0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // id=3
        0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // size=64
        0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // records=1
        0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, // meta: 0, cols=4
        0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, // fill "UUUUUUUU"
        0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, // content "bbbb..."
        0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62,
    ];

    // ── Segment 3: datidx id=4 ────────────────────────────────────
    let datidx = build_acds_datidx(sab_entries.len());

    // ── Segment 4: schdat id=5 (schema definitions, fixed) ────────
    let schdat = ACDS_SCHDAT_TEMPLATE;

    // ── Segment 5: schidx id=6 (schema index, fixed) ─────────────
    let schidx = ACDS_SCHIDX_TEMPLATE;

    // ── Segment 6: search id=7 ───────────────────────────────────
    let handles: Vec<u32> = sab_entries.iter().map(|(h, _)| h.value() as u32).collect();
    let search = build_acds_search_segment(&handles);

    // ── Segment 7: segidx id=1 ───────────────────────────────────
    // Compute offsets (all relative to section start = after jard header)
    let off_data2 = 0x80u32;
    let off_data3 = off_data2 + data2.len() as u32;
    let off_datidx = off_data3 + data3.len() as u32;
    let off_schdat = off_datidx + datidx.len() as u32;
    let off_schidx = off_schdat + schdat.len() as u32;
    let off_search = off_schidx + schidx.len() as u32;
    let off_segidx = off_search + search.len() as u32;
    let segidx_size = 192u32;

    let segidx = build_acds_segidx(
        off_segidx,
        segidx_size,
        off_data2,
        data2.len() as u32,
        off_data3,
        data3.len() as u32,
        off_datidx,
        datidx.len() as u32,
        off_schdat,
        schdat.len() as u32,
        off_schidx,
        schidx.len() as u32,
        off_search,
        search.len() as u32,
    );

    // ── Jard header ──────────────────────────────────────────────
    let total_size = off_segidx + segidx_size;
    let segidx_offset = off_segidx;
    let header = build_acds_jard_header(segidx_offset, total_size);

    // ── Assemble ─────────────────────────────────────────────────
    let mut result = Vec::with_capacity(total_size as usize);
    result.extend_from_slice(&header);
    result.extend_from_slice(&data2);
    result.extend_from_slice(data3);
    result.extend_from_slice(&datidx);
    result.extend_from_slice(schdat);
    result.extend_from_slice(schidx);
    result.extend_from_slice(&search);
    result.extend_from_slice(&segidx);

    debug_assert_eq!(result.len(), total_size as usize);
    result
}

/// Build the AcDsPrototype_1b file header ("jard", 128 bytes).
///
/// Fourteen little-endian 32-bit fields in ODA §24.1 order, followed by zero
/// padding to the declared header size. Data storage revision is distinct
/// from the preceding version field. The segment ordering emitted
/// by [`build_acds_prototype`] is fixed (segidx=1, _data_=2, thumbnail=3,
/// datidx=4, schdat=5, schidx=6, search=7), so the `*_segidx` pointers are
/// constant.
fn build_acds_jard_header(segidx_offset: u32, file_size: u32) -> Vec<u8> {
    let fields = [
        u32::from_le_bytes(*b"jard"), // file signature
        128,                          // file header size
        2,                            // unknown 1
        2,                            // version
        0,                            // unknown 2
        1,                            // data storage revision
        segidx_offset,                // segment index offset
        0,                            // segment index unknown
        8,                            // segment index entry count (null + 7)
        6,                            // schema index segment index
        4,                            // data index segment index
        7,                            // search segment index
        0,                            // previous save index
        file_size,
    ];
    let mut header = Vec::with_capacity(fields[1] as usize);
    for field in fields {
        header.extend_from_slice(&field.to_le_bytes());
    }
    header.resize(fields[1] as usize, 0);
    header
}

/// Build `_data_` segment id=2 containing one SAB record per ACIS entity.
///
/// A contiguous 20-byte record table precedes the length-prefixed SAB blobs.
/// Offsets in the table are relative to the aligned blob area, not the segment.
fn build_acds_data2_segment(entries: &[(Handle, Vec<u8>)]) -> Vec<u8> {
    let table_size = align16(entries.len() * 20);
    let records_size: usize = entries.iter().map(|(_, sab)| 4 + sab.len()).sum();
    let raw_size = 48 + table_size + records_size;
    let seg_size = align16(raw_size);
    let padding = seg_size - raw_size;

    let mut seg = Vec::with_capacity(seg_size);

    // Segment header (48 bytes)
    seg.extend_from_slice(&[0xAC, 0xD5, 0x5F, 0x64, 0x61, 0x74, 0x61, 0x5F]); // "_data_"
    seg.extend_from_slice(&2u32.to_le_bytes()); // segment_idx=2
    seg.extend_from_slice(&0u32.to_le_bytes()); // is_blob01
    seg.extend_from_slice(&(seg_size as u64).to_le_bytes()); // segment size
    seg.extend_from_slice(&1u32.to_le_bytes()); // ds_version (always 1, NOT the record count)
    seg.extend_from_slice(&0u32.to_le_bytes()); // unknown_3
    seg.extend_from_slice(&0u32.to_le_bytes()); // meta field1 = 0
    seg.extend_from_slice(&((48 + table_size) as u32 / 16).to_le_bytes()); // objdata_algn_offset
    seg.extend_from_slice(&[0x55; 8]); // fill "UUUUUUUU"

    let mut blob_offset = 0u32;
    for (handle, sab_data) in entries {
        seg.extend_from_slice(&0x14u32.to_le_bytes()); // col0 = 20
        seg.extend_from_slice(&1u32.to_le_bytes()); // schema revision, not record index
        seg.extend_from_slice(&handle.value().to_le_bytes());
        seg.extend_from_slice(&blob_offset.to_le_bytes());
        blob_offset += 4 + sab_data.len() as u32;
    }
    seg.resize(48 + table_size, 0x62);
    for (_, sab_data) in entries {
        seg.extend_from_slice(&(sab_data.len() as u32).to_le_bytes()); // SAB blob size
        seg.extend_from_slice(sab_data);
    }

    // Padding with 0x70 to 16-byte alignment
    seg.extend(std::iter::repeat_n(0x70u8, padding));

    debug_assert_eq!(seg.len(), seg_size);
    seg
}

/// Write the 48-byte AcDs segment header (signature + 6-char name + the fixed
/// field block: segment_idx, is_blob01=0, segsize, unknown_2=0, ds_version=1,
/// unknown_3=0, align offsets=0, 8× 0x55 fill).
fn acds_segment_header(seg: &mut [u8], name: &[u8; 6], segment_idx: u32) {
    let seg_len = seg.len() as u64;
    seg[0..2].copy_from_slice(&[0xAC, 0xD5]);
    seg[2..8].copy_from_slice(name);
    seg[8..12].copy_from_slice(&segment_idx.to_le_bytes());
    seg[12..16].copy_from_slice(&0u32.to_le_bytes()); // is_blob01
    seg[16..24].copy_from_slice(&seg_len.to_le_bytes()); // segsize + unknown_2
    seg[24..28].copy_from_slice(&1u32.to_le_bytes()); // ds_version (always 1)
    seg[28..32].copy_from_slice(&0u32.to_le_bytes()); // unknown_3
    seg[32..40].copy_from_slice(&0u64.to_le_bytes()); // data/objdata align offsets
    seg[40..48].copy_from_slice(&[0x55; 8]); // fill
}

/// Build `datidx` segment id=4 — one index entry per ACIS record.
///
/// Layout (matches the documented datastore reference): the 48-byte header,
/// then `num_entries` (RL), `di_unknown` (RL = 0), then one 12-byte index entry
/// per record — `(segidx = 2 [the _data_ segment], offset = i*20, schidx = 1)`.
fn build_acds_datidx(num_records: usize) -> Vec<u8> {
    let num = num_records.max(1);
    let raw = 48 + 8 + num * 12;
    let seg_size = align16(raw).max(128);
    let mut seg = vec![0x70u8; seg_size];
    acds_segment_header(&mut seg, b"datidx", 4);

    seg[48..52].copy_from_slice(&(num as u32).to_le_bytes()); // num_entries
    seg[52..56].copy_from_slice(&0u32.to_le_bytes()); // di_unknown
    let mut pos = 56;
    for i in 0..num {
        seg[pos..pos + 4].copy_from_slice(&2u32.to_le_bytes()); // segidx (→ _data_ id=2)
        seg[pos + 4..pos + 8].copy_from_slice(&((i as u32) * 20).to_le_bytes()); // offset
        seg[pos + 8..pos + 12].copy_from_slice(&1u32.to_le_bytes()); // schidx
        pos += 12;
    }
    seg
}

/// Build `search` segment id=7 — the datastore's two per-schema sorted lookup
/// indexes (matching the documented DWG datastore layout).
///
/// Both schemas start with `namidx (RL)` + `count (RL)`. Schema 0 (the record-ID
/// schema, namidx=1) then holds `count` 8-byte keys `i << 32` (sorted by record
/// index) followed by `num_ididxs = 0` and `unknown = 1`. Schema 1 (the data
/// schema, namidx=0) holds `count` 24-byte entries `(handle, 1, record_index)`
/// **sorted ascending by handle** — the handle→record lookup — followed by a
/// fixed 24-byte tail. `handles[i]` is the handle of the i-th SAB record, so the
/// record index stored is the pre-sort position.
fn build_acds_search_segment(handles: &[u32]) -> Vec<u8> {
    let n = handles.len();
    let mut content: Vec<u8> = Vec::new();
    content.extend_from_slice(&2u32.to_le_bytes()); // num_search = 2 schemas

    // Schema 0: keyed by record index.
    content.extend_from_slice(&1u32.to_le_bytes()); // schema_namidx
    content.extend_from_slice(&(n as u32).to_le_bytes()); // count
    for i in 0..n {
        content.extend_from_slice(&((i as u64) << 32).to_le_bytes());
    }
    content.extend_from_slice(&0u32.to_le_bytes()); // num_ididxs
    content.extend_from_slice(&1u32.to_le_bytes()); // unknown

    // Schema 1: keyed by entity handle → (handle, 1, record_index), sorted by
    // handle so a reader can binary-search a handle to its SAB record.
    content.extend_from_slice(&0u32.to_le_bytes()); // schema_namidx
    content.extend_from_slice(&(n as u32).to_le_bytes()); // count
    let mut by_handle: Vec<(u32, usize)> = handles
        .iter()
        .copied()
        .enumerate()
        .map(|(i, h)| (h, i))
        .collect();
    by_handle.sort_by_key(|&(h, _)| h);
    for &(handle, record_index) in &by_handle {
        content.extend_from_slice(&(handle as u64).to_le_bytes());
        content.extend_from_slice(&1u64.to_le_bytes());
        content.extend_from_slice(&(record_index as u64).to_le_bytes());
    }
    // Fixed 24-byte schema-1 tail from the reference layout.
    for v in [0u32, 0, 0, 1, 0, 0] {
        content.extend_from_slice(&v.to_le_bytes());
    }

    let raw = 48 + content.len();
    let seg_size = align16(raw).max(192);
    let mut seg = vec![0x70u8; seg_size];
    acds_segment_header(&mut seg, b"search", 7);
    seg[48..48 + content.len()].copy_from_slice(&content);
    seg
}

/// Build `segidx` segment id=1 with offsets for all other segments.
#[expect(clippy::too_many_arguments, reason = "the offset and size of each section it indexes")]
fn build_acds_segidx(
    off_segidx: u32,
    sz_segidx: u32,
    off_data2: u32,
    sz_data2: u32,
    off_data3: u32,
    sz_data3: u32,
    off_datidx: u32,
    sz_datidx: u32,
    off_schdat: u32,
    sz_schdat: u32,
    off_schidx: u32,
    sz_schidx: u32,
    off_search: u32,
    sz_search: u32,
) -> Vec<u8> {
    let mut seg = vec![0x70u8; sz_segidx as usize];

    // Segment header
    seg[0..8].copy_from_slice(&[0xAC, 0xD5, 0x73, 0x65, 0x67, 0x69, 0x64, 0x78]); // "segidx"
    seg[8..12].copy_from_slice(&1u32.to_le_bytes()); // id=1
    seg[12..16].copy_from_slice(&0u32.to_le_bytes()); // pad
    seg[16..24].copy_from_slice(&(sz_segidx as u64).to_le_bytes()); // segment size
    seg[24..32].copy_from_slice(&1u64.to_le_bytes()); // record count
    seg[32..40].copy_from_slice(&0u64.to_le_bytes()); // meta
    seg[40..48].copy_from_slice(&[0x55; 8]); // fill

    // Content: 8 entries × 12 bytes = 96 bytes
    // Entry format: (u32 offset, u32 pad=0, u32 size)
    let mut pos = 48;

    // Entry 0: null
    write_segidx_entry(&mut seg, pos, 0, 0);
    pos += 12;
    // Entry 1: segidx
    write_segidx_entry(&mut seg, pos, off_segidx, sz_segidx);
    pos += 12;
    // Entry 2: _data_ id=2
    write_segidx_entry(&mut seg, pos, off_data2, sz_data2);
    pos += 12;
    // Entry 3: _data_ id=3
    write_segidx_entry(&mut seg, pos, off_data3, sz_data3);
    pos += 12;
    // Entry 4: datidx
    write_segidx_entry(&mut seg, pos, off_datidx, sz_datidx);
    pos += 12;
    // Entry 5: schdat
    write_segidx_entry(&mut seg, pos, off_schdat, sz_schdat);
    pos += 12;
    // Entry 6: schidx
    write_segidx_entry(&mut seg, pos, off_schidx, sz_schidx);
    pos += 12;
    // Entry 7: search
    write_segidx_entry(&mut seg, pos, off_search, sz_search);
    // Rest is padding (already 0x70)

    seg
}

/// Write one segidx entry: (offset u32, pad u32, size u32).
fn write_segidx_entry(buf: &mut [u8], pos: usize, offset: u32, size: u32) {
    buf[pos..pos + 4].copy_from_slice(&offset.to_le_bytes());
    buf[pos + 4..pos + 8].copy_from_slice(&0u32.to_le_bytes());
    buf[pos + 8..pos + 12].copy_from_slice(&size.to_le_bytes());
}

/// Round up to next 16-byte boundary.
fn align16(n: usize) -> usize {
    (n + 15) & !15
}

/// Schema data template (448 bytes) — fixed content defining column
/// types and names for AcDb_Thumbnail_Schema and AcDb3DSolid_ASM_Data.
#[rustfmt::skip]
const ACDS_SCHDAT_TEMPLATE: &[u8] = &[
    // Segment header
    0xAC, 0xD5, 0x73, 0x63, 0x68, 0x64, 0x61, 0x74, // "schdat"
    0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // id=5
    0xC0, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // size=448
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // records=1
    0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // meta: field_count=20
    0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, // fill
    // Column type definitions (8 bytes each: type u32, flags u32)
    0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    // Schema field descriptors
    0x02, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x0F, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00,
    0x00, 0x00, 0x0F, 0x00, 0x00, 0x00, 0x00, 0x00,
    // Schema records (sub-structures)
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x08, 0x00, 0x00, 0x00, 0x06, 0x00,
    0x00, 0x00, 0x07, 0x00, 0x00, 0x00, 0x01, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00,
    // NUL-terminated schema field name strings
    0x73, 0x73, 0x73, // "sss" (separator/padding?)
    0x07, 0x00, 0x00, 0x00,
    // "AcDbDs::ID"
    0x41, 0x63, 0x44, 0x62, 0x44, 0x73, 0x3A, 0x3A, 0x49, 0x44, 0x00,
    // "Thumbnail_Data"
    0x54, 0x68, 0x75, 0x6D, 0x62, 0x6E, 0x61, 0x69, 0x6C, 0x5F, 0x44, 0x61, 0x74, 0x61, 0x00,
    // "ASM_Data"
    0x41, 0x53, 0x4D, 0x5F, 0x44, 0x61, 0x74, 0x61, 0x00,
    // "AcDbDs::TreatedAsObjectData"
    0x41, 0x63, 0x44, 0x62, 0x44, 0x73, 0x3A, 0x3A,
    0x54, 0x72, 0x65, 0x61, 0x74, 0x65, 0x64, 0x41, 0x73, 0x4F, 0x62, 0x6A, 0x65, 0x63, 0x74, 0x44,
    0x61, 0x74, 0x61, 0x00,
    // "AcDbDs::Legacy"
    0x41, 0x63, 0x44, 0x62, 0x44, 0x73, 0x3A, 0x3A, 0x4C, 0x65, 0x67, 0x61, 0x63, 0x79, 0x00,
    // "AcDs:Indexable"
    0x41, 0x63, 0x44, 0x73, 0x3A, 0x49, 0x6E, 0x64, 0x65, 0x78, 0x61, 0x62, 0x6C, 0x65, 0x00,
    // "AcDbDs::HandleAttribute"
    0x41, 0x63, 0x44, 0x62, 0x44, 0x73, 0x3A, 0x3A, 0x48, 0x61, 0x6E, 0x64, 0x6C, 0x65, 0x41,
    0x74, 0x74, 0x72, 0x69, 0x62, 0x75, 0x74, 0x65, 0x00,
    // Padding to 448 bytes
    0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70,
];

/// Schema index template (448 bytes) — fixed content listing schema
/// names and column offset tables.
#[rustfmt::skip]
const ACDS_SCHIDX_TEMPLATE: &[u8] = &[
    // Segment header
    0xAC, 0xD5, 0x73, 0x63, 0x68, 0x69, 0x64, 0x78, // "schidx"
    0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // id=6
    0xC0, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // size=448
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // records=1
    0x0F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // meta: 15
    0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, // fill
    // Schema index content
    0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0x40, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x05, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0xC0, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00,
    0x05, 0x00, 0x00, 0x00, 0xD2, 0x00, 0x00, 0x00,
    0x04, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0xE4, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0x05, 0x00, 0x00, 0x00, 0xF6, 0x00, 0x00, 0x00,
    0x0C, 0xF1, 0x0A, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00,
    0x05, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00,
    0x04, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0x18, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0x05, 0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0x28, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00,
    0x05, 0x00, 0x00, 0x00, 0x30, 0x00, 0x00, 0x00,
    0x04, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    0x38, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
    // Schema names (NUL-terminated strings)
    0x06, 0x00, 0x00, 0x00,
    // "AcDb_Thumbnail_Schema"
    0x41, 0x63, 0x44, 0x62, 0x5F, 0x54, 0x68, 0x75, 0x6D, 0x62, 0x6E, 0x61,
    0x69, 0x6C, 0x5F, 0x53, 0x63, 0x68, 0x65, 0x6D, 0x61, 0x00,
    // "AcDb3DSolid_ASM_Data"
    0x41, 0x63, 0x44, 0x62, 0x33, 0x44,
    0x53, 0x6F, 0x6C, 0x69, 0x64, 0x5F, 0x41, 0x53, 0x4D, 0x5F, 0x44, 0x61, 0x74, 0x61, 0x00,
    // "AcDbDs::TreatedAsObjectDataSchema"
    0x41,
    0x63, 0x44, 0x62, 0x44, 0x73, 0x3A, 0x3A, 0x54, 0x72, 0x65, 0x61, 0x74, 0x65, 0x64, 0x41, 0x73,
    0x4F, 0x62, 0x6A, 0x65, 0x63, 0x74, 0x44, 0x61, 0x74, 0x61, 0x53, 0x63, 0x68, 0x65, 0x6D, 0x61,
    0x00,
    // "AcDbDs::LegacySchema"
    0x41, 0x63, 0x44, 0x62, 0x44, 0x73, 0x3A, 0x3A, 0x4C, 0x65, 0x67, 0x61, 0x63, 0x79,
    0x53, 0x63, 0x68, 0x65, 0x6D, 0x61, 0x00,
    // "AcDbDs::IndexedPropertySchema"
    0x41, 0x63, 0x44, 0x62, 0x44, 0x73, 0x3A, 0x3A, 0x49, 0x6E,
    0x64, 0x65, 0x78, 0x65, 0x64, 0x50, 0x72, 0x6F, 0x70, 0x65, 0x72, 0x74, 0x79, 0x53, 0x63, 0x68,
    0x65, 0x6D, 0x61, 0x00,
    // "AcDbDs::HandleAttributeSchema"
    0x41, 0x63, 0x44, 0x62, 0x44, 0x73, 0x3A, 0x3A, 0x48, 0x61, 0x6E, 0x64,
    0x6C, 0x65, 0x41, 0x74, 0x74, 0x72, 0x69, 0x62, 0x75, 0x74, 0x65, 0x53, 0x63, 0x68, 0x65, 0x6D,
    0x61, 0x00,
    // Padding
    0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70,
    0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70,
    0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70, 0x70,
];

// ════════════════════════════════════════════════════════════════════════════
//  Tests
// ════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_history_keeps_source_bytes_without_hiding_edits() {
        use crate::objects::{
            DynamicBlockData, DynamicBlockObject, ObjectType, SolidHistoryOperation,
            SolidHistorySweep,
        };
        use crate::{
            entities::{EntityType, Line},
            types::Vector3,
            DwgReader,
        };
        use std::io::Cursor;
        let mut doc = CadDocument::new();
        let mut history = DynamicBlockObject::new("ACSH_EXTRUSION_CLASS", "AcDbShExtrusion");
        history.handle = doc.allocate_handle();
        let handle = history.handle;
        history.data = DynamicBlockData::SolidHistoryNode(SolidHistoryOperation::Extrusion(
            Box::new(SolidHistorySweep {
                direction: Vector3::UNIT_Z,
                ..Default::default()
            }),
        ));
        doc.objects
            .insert(handle, ObjectType::DynamicBlock(history));
        let mut source =
            DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&doc).unwrap()))
                .read()
                .unwrap();
        let original = source.raw_records[&handle.value()].1.data.clone();
        source
            .add_entity(EntityType::Line(Line::from_points(
                Vector3::ZERO,
                Vector3::UNIT_X,
            )))
            .unwrap();
        let saved = DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&source).unwrap()))
            .read()
            .unwrap();
        assert_eq!(saved.raw_records[&handle.value()].1.data, original);
        assert_eq!(saved.model_space_entities().count(), 1);
        let ObjectType::DynamicBlock(history) = source.objects.get_mut(&handle).unwrap() else {
            panic!("History missing")
        };
        let DynamicBlockData::SolidHistoryNode(SolidHistoryOperation::Extrusion(history)) =
            &mut history.data
        else {
            panic!("Extrusion missing")
        };
        history.direction = Vector3::new(0.0, 0.0, 12.0);
        let edited = DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&source).unwrap()))
            .read()
            .unwrap();
        assert_ne!(edited.raw_records[&handle.value()].1.data, original);
        assert_eq!(edited.objects[&handle], source.objects[&handle]);
    }
    #[test]
    fn acds_record_table_indexes_each_length_prefixed_blob() {
        for count in [1, 2, 7, 8, 16] {
            let entries: Vec<_> = (0..count)
                .map(|index| {
                    (
                        Handle::new(0x100 + index as u64),
                        vec![index as u8; 31 + index * 19],
                    )
                })
                .collect();
            let data = build_acds_data2_segment(&entries);
            let index = build_acds_datidx(count);
            let read_u32 = |bytes: &[u8], offset| {
                u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize
            };
            let blob_base = read_u32(&data, 36) * 16;
            assert_eq!(blob_base, 48 + align16(count * 20));
            let mut expected_offset = 0;
            for (i, (handle, blob)) in entries.iter().enumerate() {
                let record = 48 + read_u32(&index, 60 + i * 12);
                assert_eq!(record, 48 + i * 20);
                assert_eq!(read_u32(&data, record), 20);
                assert_eq!(read_u32(&data, record + 4), 1);
                assert_eq!(
                    u64::from_le_bytes(data[record + 8..record + 16].try_into().unwrap()),
                    handle.value()
                );
                let offset = read_u32(&data, record + 16);
                assert_eq!(offset, expected_offset);
                assert_eq!(read_u32(&data, blob_base + offset), blob.len());
                assert_eq!(
                    &data[blob_base + offset + 4..blob_base + offset + 4 + blob.len()],
                    blob
                );
                expected_offset += 4 + blob.len();
            }
        }
    }

    fn class_names(classes: &crate::classes::DxfClassCollection) -> Vec<String> {
        classes
            .iter()
            .map(|class| class.dxf_name.to_ascii_uppercase())
            .collect()
    }

    fn layer_filter_document() -> CadDocument {
        use crate::objects::{ClassObject, ClassObjectData, LayerFilter, ObjectType};

        let mut document = CadDocument::new();
        let mut filter = ClassObject::new(ClassObjectData::LayerFilter(LayerFilter {
            names: vec!["WALLS".into()],
        }));
        filter.handle = document.allocate_handle();
        document
            .objects
            .insert(filter.handle, ObjectType::ClassObject(filter));
        document
    }

    #[test]
    fn legacy_class_table_keeps_the_classes_objects_are_written_under() {
        let mut document = layer_filter_document();
        document.version = DxfVersion::AC1024;
        let mut legacy = document.classes.clone();
        legacy.retain_legacy_dwg_classes();
        assert!(!legacy.contains("LAYERFILTER"));

        prepare_legacy_classes(&mut document);

        // The legacy profile first, then the class the layer filter needs.
        let mut expected = class_names(&legacy);
        expected.push("LAYERFILTER".to_string());
        assert_eq!(class_names(&document.classes), expected);
    }

    #[test]
    fn legacy_write_keeps_class_registered_objects() {
        use crate::objects::{ClassObjectData, ObjectType};

        let mut document = layer_filter_document();
        document.version = DxfVersion::AC1024;
        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let decoded = crate::io::dwg::DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .unwrap();

        let filters: Vec<_> = decoded
            .objects
            .values()
            .filter_map(|object| match object {
                ObjectType::ClassObject(object) => match &object.data {
                    ClassObjectData::LayerFilter(filter) => Some(filter.names.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(filters, [vec!["WALLS".to_string()]]);
    }

    #[test]
    fn same_version_legacy_write_keeps_the_source_class_table() {
        let mut document = CadDocument::new();
        document.version = DxfVersion::AC1024;
        document.dwg_source_version = Some(DxfVersion::AC1024);

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let decoded = crate::io::dwg::DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .unwrap();

        assert_eq!(
            class_names(&decoded.classes),
            class_names(&document.classes)
        );
        for class in document.classes.iter() {
            assert_eq!(
                decoded
                    .classes
                    .get_by_name(&class.dxf_name)
                    .map(|c| c.class_number),
                Some(class.class_number),
                "{} was renumbered",
                class.dxf_name
            );
        }
    }

    #[test]
    fn object_without_its_class_gets_it_declared_instead_of_written_as_class_500() {
        use crate::objects::{ClassObjectData, ObjectType};

        let mut document = layer_filter_document();
        document.version = DxfVersion::AC1024;
        document.dwg_source_version = Some(DxfVersion::AC1024);
        let mut classes = crate::classes::DxfClassCollection::new();
        for class in document.classes.iter() {
            if !class.dxf_name.eq_ignore_ascii_case("LAYERFILTER") {
                classes.push_preserving(class.clone());
            }
        }
        let numbers: Vec<_> = classes
            .iter()
            .map(|class| (class.dxf_name.clone(), class.class_number))
            .collect();
        document.classes = classes;
        let source_objects = document.objects.len();

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let decoded = crate::io::dwg::DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .unwrap();

        assert_eq!(decoded.objects.len(), source_objects);
        assert!(decoded.classes.contains("LAYERFILTER"));
        for (name, number) in numbers {
            assert_eq!(
                decoded.classes.get_by_name(&name).map(|c| c.class_number),
                Some(number)
            );
        }
        assert!(decoded.objects.values().any(|object| matches!(
            object,
            ObjectType::ClassObject(o)
                if matches!(&o.data, ClassObjectData::LayerFilter(f) if f.names == ["WALLS"])
        )));
    }

    #[test]
    fn entity_without_its_class_gets_it_declared() {
        use crate::entities::{EntityType, MultiLeader, Wipeout};
        use crate::types::Vector3;

        // A drawing whose source file never held a MULTILEADER or a WIPEOUT,
        // so its class table lacks both, then gains one of each. Readers
        // resolve classes by position, so the source table is numbered
        // without gaps, as a file written by AutoCAD would be.
        let mut document = CadDocument::new();
        let mut classes = crate::classes::DxfClassCollection::new();
        for class in document.classes.iter() {
            if !["MULTILEADER", "WIPEOUT"]
                .iter()
                .any(|name| class.dxf_name.eq_ignore_ascii_case(name))
            {
                let mut class = class.clone();
                class.class_number = 500 + classes.len() as i16;
                classes.push_preserving(class);
            }
        }
        let numbers: Vec<_> = classes
            .iter()
            .map(|class| (class.dxf_name.clone(), class.class_number))
            .collect();
        document.classes = classes;
        document
            .add_entity(EntityType::MultiLeader(Box::new(MultiLeader::with_text(
                "note",
                Vector3::new(10.0, 5.0, 0.0),
                vec![Vector3::ZERO, Vector3::new(10.0, 5.0, 0.0)],
            ))))
            .unwrap();
        document
            .add_entity(EntityType::Wipeout(Box::new(Wipeout::rectangular(
                Vector3::ZERO,
                10.0,
                5.0,
            ))))
            .unwrap();

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let decoded = crate::io::dwg::DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .unwrap();

        assert!(decoded.classes.contains("MULTILEADER"));
        assert!(decoded.classes.contains("WIPEOUT"));
        // The source classes keep their places and numbers; the new ones go
        // at the end, and every number still matches its position.
        let decoded_classes: Vec<_> = decoded.classes.iter().collect();
        for (index, class) in decoded_classes.iter().enumerate() {
            assert_eq!(class.class_number, 500 + index as i16, "{}", class.dxf_name);
        }
        for (class, (name, number)) in decoded_classes.iter().zip(&numbers) {
            assert_eq!((&class.dxf_name, class.class_number), (name, *number));
        }
        let mut added: Vec<_> = decoded_classes[numbers.len()..]
            .iter()
            .map(|class| class.dxf_name.to_uppercase())
            .collect();
        added.sort();
        assert_eq!(added, ["MULTILEADER", "WIPEOUT"]);
        let types: Vec<_> = decoded
            .model_space_entities()
            .map(|entity| entity.as_entity().entity_type())
            .collect();
        assert!(types.contains(&"MULTILEADER"), "{types:?}");
        assert!(types.contains(&"WIPEOUT"), "{types:?}");
    }

    #[test]
    fn test_validate_version_r2007_ok() {
        validate_version(DxfVersion::AC1021).unwrap();
    }

    #[test]
    fn test_validate_version_unknown_rejected() {
        let result = validate_version(DxfVersion::Unknown);
        assert!(result.is_err());
    }

    #[test]
    fn test_validate_version_r2000_ok() {
        validate_version(DxfVersion::AC1015).unwrap();
    }

    #[test]
    fn test_validate_version_r2004_ok() {
        validate_version(DxfVersion::AC1018).unwrap();
    }

    #[test]
    fn test_validate_version_r2010_ok() {
        validate_version(DxfVersion::AC1024).unwrap();
    }

    #[test]
    fn class_metadata_matches_emitted_records() {
        let document = CadDocument::with_version(DxfVersion::AC1032);
        let action_param = document
            .classes
            .get_by_name("ACDBASSOCCOMPOUNDACTIONPARAM")
            .expect("action parameter class");
        let point_ref = document
            .classes
            .get_by_name("ACDBASSOCOSNAPPOINTREFACTIONPARAM")
            .expect("point reference class");
        assert!(!action_param.was_zombie);
        assert!(!point_ref.was_zombie);

        let (_, _, _, _, counts, complete) = DwgObjectWriter::new(&document)
            .expect("object writer")
            .write_with_class_metadata();
        let classes = reconciled_classes(&document, &counts, complete);
        let by_name = |name: &str| {
            classes
                .iter()
                .find(|class| class.dxf_name.eq_ignore_ascii_case(name))
                .expect("class entry")
        };

        assert!(by_name("ACDBASSOCCOMPOUNDACTIONPARAM").was_zombie);
        assert!(by_name("ACDBASSOCOSNAPPOINTREFACTIONPARAM").was_zombie);
        assert!(by_name("ACDBDICTIONARYWDFLT").instance_count > 0);
    }

    #[test]
    fn imported_hatch_links_survive_unrelated_edits() {
        use crate::entities::{BoundaryPath, Circle, EntityType, Hatch, Line};
        use crate::DwgReader;
        let mut d = CadDocument::with_version(DxfVersion::AC1015);
        let edge = d.add_entity(EntityType::Circle(Circle::new())).unwrap();
        let mut add = |source: Option<Handle>| {
            let mut hatch = Hatch::solid();
            hatch.is_associative = true;
            let mut path = BoundaryPath::new();
            path.boundary_handles.extend(source);
            hatch.paths.push(path);
            d.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap()
        };
        let empty = add(None);
        let linked = add(Some(edge));
        // Encode the source state without the public writer's repair pass.
        let mut out = Cursor::new(Vec::new());
        write_ac15(&mut out, &d, d.version).unwrap();
        let mut read = DwgReader::from_stream(Cursor::new(out.into_inner()))
            .read()
            .unwrap();
        let check = |doc: &CadDocument| {
            let Some(EntityType::Hatch(h)) = doc.get_entity(empty) else {
                panic!("missing hatch")
            };
            let Some(EntityType::Hatch(other)) = doc.get_entity(linked) else {
                panic!("missing hatch")
            };
            assert_eq!(other.paths[0].boundary_handles, [edge]);
            assert_eq!(
                (
                    h.is_associative,
                    doc.get_entity(edge).unwrap().common().reactors.clone()
                ),
                (true, vec![])
            );
        };
        check(&read);
        read.add_entity(EntityType::Line(Line::from_coords(
            0., 0., 0., 100., 0., 0.,
        )))
        .unwrap();
        let bytes = DwgWriter::write_to_vec(&read).unwrap();
        check(&DwgReader::from_stream(Cursor::new(bytes)).read().unwrap());

        // A changed source list is a new association, and a removed
        // boundary must not leave a dangling link.
        if let Some(EntityType::Hatch(h)) = read.get_entity_mut(empty) {
            h.paths[0].boundary_handles.push(edge);
        }
        let mut prepared = std::borrow::Cow::Borrowed(&read);
        prepare_references(&mut prepared, true);
        assert_eq!(
            prepared.get_entity(edge).unwrap().common().reactors,
            [empty]
        );
        read.remove_entity(edge).unwrap();
        let mut prepared = std::borrow::Cow::Borrowed(&read);
        prepare_references(&mut prepared, true);
        let Some(EntityType::Hatch(h)) = prepared.get_entity(linked) else {
            panic!("missing hatch")
        };
        assert!(!h.is_associative);
        assert!(h.paths[0].boundary_handles.is_empty());
    }

    #[test]
    fn output_copy_repairs_associative_hatch_reactors() {
        use crate::entities::{BoundaryPath, Circle, EntityType, Hatch};

        let mut document = CadDocument::with_version(DxfVersion::AC1032);
        let boundary = document
            .add_entity(EntityType::Circle(Circle::new()))
            .expect("boundary");
        let mut hatch = Hatch::solid();
        hatch.is_associative = true;
        let mut path = BoundaryPath::new();
        path.boundary_handles.push(boundary);
        hatch.paths.push(path);
        let hatch_handle = document
            .add_entity(EntityType::Hatch(Box::new(hatch)))
            .expect("hatch");

        let mut prepared = std::borrow::Cow::Borrowed(&document);
        prepare_database_references(&mut prepared);

        assert!(document
            .get_entity(boundary)
            .unwrap()
            .common()
            .reactors
            .is_empty());
        assert!(prepared
            .get_entity(boundary)
            .unwrap()
            .common()
            .reactors
            .contains(&hatch_handle));
    }

    #[test]
    fn output_copy_synchronizes_layout_dictionary_names() {
        use crate::objects::ObjectType;

        let mut document = CadDocument::with_version(DxfVersion::AC1032);
        let dictionary_handle = document.header.acad_layout_dict_handle;
        let layout_handle = match document.objects.get(&dictionary_handle) {
            Some(ObjectType::Dictionary(dictionary)) => dictionary.entries[0].1,
            _ => panic!("layout dictionary"),
        };
        if let Some(ObjectType::Layout(layout)) = document.objects.get_mut(&layout_handle) {
            layout.name = "Renamed".to_string();
        }

        let mut prepared = std::borrow::Cow::Borrowed(&document);
        prepare_database_references(&mut prepared);

        let dictionary = match prepared.objects.get(&dictionary_handle) {
            Some(ObjectType::Dictionary(dictionary)) => dictionary,
            _ => panic!("layout dictionary"),
        };
        assert_eq!(dictionary.get("Renamed"), Some(layout_handle));
    }

    #[test]
    fn same_version_roundtrip_preserves_non_entity_data_store_section() {
        use crate::io::dwg::DwgReader;
        use crate::objects::ObjectType;
        use std::sync::Arc;

        let mut document = CadDocument::with_version(DxfVersion::AC1032);
        let layout_handle = document
            .objects
            .iter()
            .find_map(|(handle, object)| matches!(object, ObjectType::Layout(_)).then_some(*handle))
            .expect("default layout");
        document.dwg_source_version = Some(DxfVersion::AC1032);
        document.dwg_data_store_handles.insert(layout_handle);
        document.raw_acds_data = Some(Arc::new(build_acds_prototype(&[])));

        let bytes = DwgWriter::write_to_vec(&document).expect("write drawing");
        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let roundtripped = reader.read().expect("read drawing");

        assert!(roundtripped.raw_acds_data.is_some());
        assert!(roundtripped.dwg_data_store_handles.contains(&layout_handle));
    }

    #[test]
    fn test_build_template() {
        let t = build_template(&[], 1, 1).unwrap();
        assert_eq!(t.len(), 4);
        assert_eq!(t, [0, 0, 1, 0]);
    }

    #[test]
    fn test_build_template_with_description() {
        let t = build_template(b"metric", 1, 1).unwrap();
        assert_eq!(&t[..2], &6i16.to_le_bytes());
        assert_eq!(&t[2..8], b"metric");
        assert_eq!(&t[8..], &1i16.to_le_bytes());
        build_template(&[], 1, 2).unwrap_err();
    }

    #[test]
    fn test_build_obj_free_space() {
        let doc = CadDocument::new();
        let data = build_obj_free_space(DxfVersion::AC1015, &doc, 42);
        // Int32(0) + UInt32(42) + 8 date + UInt32(0) + 1 + 32
        assert_eq!(data.len(), 4 + 4 + 8 + 4 + 1 + 32);
        // Check handle count at offset 4
        let count = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        assert_eq!(count, 42);

        let data = build_obj_free_space(DxfVersion::AC1032, &doc, 0xA5);
        assert_eq!(data.len(), 89);
        assert_eq!(&data[8..16], &0xA5u64.to_le_bytes());
        assert_eq!(data[24], 4);
        assert_eq!(&data[73..81], &0xFFFF_FFFFu64.to_le_bytes());
    }

    #[test]
    fn test_build_file_dep_list() {
        let d = build_file_dep_list(&CadDocument::new()).unwrap();
        assert_eq!(d.len(), 8);
    }

    #[test]
    fn test_build_rev_history() {
        let d = build_rev_history();
        assert_eq!(d.len(), 16);
    }

    #[test]
    fn test_build_summary_info_ac18() {
        let d = build_summary_info(
            DxfVersion::AC1018,
            &SummaryInfo::default(),
            encoding_rs::WINDOWS_1252.into(),
        );
        // 8 × 3 bytes (u16(1) + ANSI null) + 8 + 16 + 2 + 8 = 58
        assert_eq!(d.len(), 58);
        assert_eq!(u16::from_le_bytes([d[0], d[1]]), 1);
        assert_eq!(d[2], 0);
        // Next string starts at offset 3
        assert_eq!(u16::from_le_bytes([d[3], d[4]]), 1);
    }

    #[test]
    fn test_build_summary_info_ac21() {
        let d = build_summary_info(
            DxfVersion::AC1021,
            &SummaryInfo::default(),
            encoding_rs::WINDOWS_1252.into(),
        );
        // 8 × 4 bytes (u16(1) + UTF-16LE null) + 8 + 16 + 2 + 8 = 66
        assert_eq!(d.len(), 66);
        // First string: u16(1) + 00 00
        assert_eq!(u16::from_le_bytes([d[0], d[1]]), 1);
        assert_eq!(d[2], 0);
        assert_eq!(d[3], 0);
        // Next string starts at offset 4
        assert_eq!(u16::from_le_bytes([d[4], d[5]]), 1);
    }

    #[test]
    fn test_build_summary_info_writes_properties() {
        let info = SummaryInfo {
            title: "Kanal S\u{fc}d".into(),
            custom_properties: vec![
                ("Plan".into(), "B-1".into()),
                (String::new(), String::new()),
            ],
            ..SummaryInfo::default()
        };
        // R2004: drawing code page, one byte per character
        let d = build_summary_info(DxfVersion::AC1018, &info, encoding_rs::WINDOWS_1252.into());
        assert_eq!(u16::from_le_bytes([d[0], d[1]]), 10);
        assert_eq!(&d[2..12], b"Kanal S\xfcd\0");
        // Seven empty strings, 24 bytes of timers, then one property (the empty pair is skipped)
        let count_at = 12 + 7 * 3 + 24;
        assert_eq!(u16::from_le_bytes([d[count_at], d[count_at + 1]]), 1);
        assert_eq!(&d[count_at + 2..count_at + 9], b"\x05\0Plan\0");
        assert_eq!(d.len(), count_at + 2 + 7 + 6 + 8);
        // R2007+: UTF-16LE, count in code units
        let d = build_summary_info(DxfVersion::AC1021, &info, encoding_rs::WINDOWS_1252.into());
        assert_eq!(u16::from_le_bytes([d[0], d[1]]), 10);
        assert_eq!(u16::from_le_bytes([d[16], d[17]]), 0xfc);
    }

    #[test]
    fn test_write_to_vec_r2000() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1015;
        let result = DwgWriter::write_to_vec(&doc);
        assert!(result.is_ok());
        let bytes = result.unwrap();
        // AC15 file header magic: "AC1015"
        assert!(bytes.len() > 100);
        let magic = std::str::from_utf8(&bytes[0..6]).unwrap_or("");
        assert_eq!(magic, "AC1015");
    }

    #[test]
    fn test_write_to_vec_r2004() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1018;
        let result = DwgWriter::write_to_vec(&doc);
        assert!(result.is_ok());
        let bytes = result.unwrap();
        assert!(bytes.len() > 0x100);
        // AC18 magic at offset 0
        let magic = std::str::from_utf8(&bytes[0..6]).unwrap_or("");
        assert_eq!(magic, "AC1018");
    }

    #[test]
    fn test_write_to_vec_r2010() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1024;
        let result = DwgWriter::write_to_vec(&doc);
        assert!(result.is_ok());
        let bytes = result.unwrap();
        assert!(bytes.len() > 0x100);
    }

    #[test]
    fn test_write_to_vec_r2013() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1027;
        let result = DwgWriter::write_to_vec(&doc);
        result.unwrap();
    }

    #[test]
    fn test_write_to_vec_r2018() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let result = DwgWriter::write_to_vec(&doc);
        result.unwrap();
    }

    #[test]
    fn test_write_to_vec_r2007() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1021;
        let result = DwgWriter::write_to_vec(&doc);
        assert!(result.is_ok(), "AC1021 writing should succeed");
        let bytes = result.unwrap();
        assert!(
            bytes.len() > 0x480,
            "AC1021 file should be larger than header"
        );
        let magic = std::str::from_utf8(&bytes[0..6]).unwrap_or("");
        assert_eq!(magic, "AC1021");
    }

    #[test]
    fn test_uses_ac21_format() {
        assert!(uses_ac21_format(DxfVersion::AC1021));
        assert!(!uses_ac21_format(DxfVersion::AC1018));
        assert!(!uses_ac21_format(DxfVersion::AC1024));
        assert!(!uses_ac21_format(DxfVersion::AC1015));
    }

    #[test]
    fn test_write_to_vec_r14() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1014;
        let result = DwgWriter::write_to_vec(&doc);
        assert!(result.is_ok());
        let bytes = result.unwrap();
        let magic = std::str::from_utf8(&bytes[0..6]).unwrap_or("");
        assert_eq!(magic, "AC1014");
    }

    #[test]
    fn test_roundtrip_file_write() {
        let doc = CadDocument::new();
        let mut doc2 = doc.clone();
        doc2.version = DxfVersion::AC1015;

        let bytes = DwgWriter::write_to_vec(&doc2).unwrap();
        // Verify non-trivial output
        assert!(bytes.len() > 200, "DWG file should be non-trivial");
    }

    #[test]
    fn test_pre_r2013_write_uses_legacy_document_profile() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1015;

        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let mut reader = crate::io::dwg::DwgReader::from_stream(Cursor::new(bytes));
        let decoded = reader.read().unwrap();

        // Mirrors the compact profile in validated R2000 fixtures.
        let mut expected = doc.classes.clone();
        expected.retain_legacy_dwg_classes();
        assert_eq!(decoded.classes.len(), expected.len());
        assert_eq!(decoded.objects.len(), 14); // includes AcDbVariableDictionary (#408)
    }

    #[test]
    fn test_prepare_header_syncs_null_handles() {
        // Simulate the bug: create a document and zero out all header handles
        // (as would happen after reading a DWG with a broken header reader).
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1015;

        // Save correct handles for later verification
        let correct_block_control = doc.block_records.handle();
        let correct_layer_control = doc.layers.handle();
        let correct_style_control = doc.text_styles.handle();
        let correct_ltype_control = doc.line_types.handle();
        let correct_view_control = doc.views.handle();
        let correct_ucs_control = doc.ucss.handle();
        let correct_vport_control = doc.vports.handle();
        let correct_appid_control = doc.app_ids.handle();
        let correct_dimstyle_control = doc.dim_styles.handle();
        let correct_root_dict = doc.header.named_objects_dict_handle;

        // Zero out all header handles (simulate the reader bug)
        doc.header.block_control_handle = Handle::NULL;
        doc.header.layer_control_handle = Handle::NULL;
        doc.header.style_control_handle = Handle::NULL;
        doc.header.linetype_control_handle = Handle::NULL;
        doc.header.view_control_handle = Handle::NULL;
        doc.header.ucs_control_handle = Handle::NULL;
        doc.header.vport_control_handle = Handle::NULL;
        doc.header.appid_control_handle = Handle::NULL;
        doc.header.dimstyle_control_handle = Handle::NULL;
        doc.header.named_objects_dict_handle = Handle::NULL;
        doc.header.acad_group_dict_handle = Handle::NULL;
        doc.header.acad_mlinestyle_dict_handle = Handle::NULL;
        doc.header.acad_layout_dict_handle = Handle::NULL;
        doc.header.bylayer_linetype_handle = Handle::NULL;
        doc.header.byblock_linetype_handle = Handle::NULL;
        doc.header.continuous_linetype_handle = Handle::NULL;
        doc.header.current_layer_handle = Handle::NULL;
        doc.header.current_text_style_handle = Handle::NULL;
        doc.header.current_dimstyle_handle = Handle::NULL;
        doc.header.current_linetype_handle = Handle::NULL;

        // prepare_header should sync all handles from document objects
        let handle_map = vec![(1u64, 0u32), (2, 100), (3, 200)]; // dummy
        let prepared = prepare_header(&doc, &handle_map, &None);

        // Table control handles must be synced from the actual table objects
        assert_eq!(
            prepared.block_control_handle, correct_block_control,
            "block_control_handle should be synced from block_records.handle()"
        );
        assert_eq!(
            prepared.layer_control_handle, correct_layer_control,
            "layer_control_handle should be synced from layers.handle()"
        );
        assert_eq!(
            prepared.style_control_handle, correct_style_control,
            "style_control_handle should be synced from text_styles.handle()"
        );
        assert_eq!(
            prepared.linetype_control_handle, correct_ltype_control,
            "linetype_control_handle should be synced from line_types.handle()"
        );
        assert_eq!(
            prepared.view_control_handle, correct_view_control,
            "view_control_handle should be synced from views.handle()"
        );
        assert_eq!(
            prepared.ucs_control_handle, correct_ucs_control,
            "ucs_control_handle should be synced from ucss.handle()"
        );
        assert_eq!(
            prepared.vport_control_handle, correct_vport_control,
            "vport_control_handle should be synced from vports.handle()"
        );
        assert_eq!(
            prepared.appid_control_handle, correct_appid_control,
            "appid_control_handle should be synced from app_ids.handle()"
        );
        assert_eq!(
            prepared.dimstyle_control_handle, correct_dimstyle_control,
            "dimstyle_control_handle should be synced from dim_styles.handle()"
        );

        // Root dictionary must be found
        assert_eq!(
            prepared.named_objects_dict_handle, correct_root_dict,
            "named_objects_dict_handle should be found by scanning objects"
        );
        assert!(
            !prepared.named_objects_dict_handle.is_null(),
            "named_objects_dict_handle must not be NULL"
        );

        // Dict handles from root dict entries must be resolved
        assert!(
            !prepared.acad_group_dict_handle.is_null(),
            "acad_group_dict_handle must be resolved from root dict"
        );
        assert!(
            !prepared.acad_mlinestyle_dict_handle.is_null(),
            "acad_mlinestyle_dict_handle must be resolved from root dict"
        );
        assert!(
            !prepared.acad_layout_dict_handle.is_null(),
            "acad_layout_dict_handle must be resolved from root dict"
        );

        // Linetype handles must be resolved
        assert!(
            !prepared.bylayer_linetype_handle.is_null(),
            "bylayer_linetype_handle must be resolved"
        );
        assert!(
            !prepared.byblock_linetype_handle.is_null(),
            "byblock_linetype_handle must be resolved"
        );
        assert!(
            !prepared.continuous_linetype_handle.is_null(),
            "continuous_linetype_handle must be resolved"
        );

        // Current style handles must be resolved
        assert!(
            !prepared.current_layer_handle.is_null(),
            "current_layer_handle must be resolved"
        );
        assert!(
            !prepared.current_text_style_handle.is_null(),
            "current_text_style_handle must be resolved"
        );
        assert!(
            !prepared.current_dimstyle_handle.is_null(),
            "current_dimstyle_handle must be resolved"
        );
        assert!(
            !prepared.current_linetype_handle.is_null(),
            "current_linetype_handle must be resolved (default to ByLayer)"
        );
    }

    #[test]
    fn test_prepare_header_prefers_dictionary_standard_mlinestyle() {
        let mut doc = CadDocument::new();
        let dictionary_standard = doc.header.current_multiline_style_handle;
        let orphan_handle = (1..dictionary_standard.value())
            .map(Handle::new)
            .find(|handle| !doc.objects.contains_key(handle))
            .expect("an unused lower handle");
        let mut orphan = crate::objects::MLineStyle::standard();
        orphan.handle = orphan_handle;
        doc.objects.insert(
            orphan_handle,
            crate::objects::ObjectType::MLineStyle(orphan),
        );
        doc.header.current_multiline_style_handle = Handle::NULL;

        let prepared = prepare_header(&doc, &[], &None);

        assert_eq!(
            prepared.current_multiline_style_handle, dictionary_standard,
            "the ACAD_MLINESTYLE dictionary entry should be authoritative"
        );
    }

    #[test]
    fn test_prepare_header_mlinestyle_recovery_is_deterministic() {
        let mut doc = CadDocument::new();
        let dictionary_handle = doc.header.acad_mlinestyle_dict_handle;
        let original_standard = doc.header.current_multiline_style_handle;
        let recovery_handle = (1..original_standard.value())
            .map(Handle::new)
            .find(|handle| !doc.objects.contains_key(handle))
            .expect("an unused lower handle");
        let mut recovery = crate::objects::MLineStyle::standard();
        recovery.handle = recovery_handle;
        doc.objects.insert(
            recovery_handle,
            crate::objects::ObjectType::MLineStyle(recovery),
        );
        let crate::objects::ObjectType::Dictionary(dictionary) = doc
            .objects
            .get_mut(&dictionary_handle)
            .expect("ACAD_MLINESTYLE dictionary")
        else {
            panic!("ACAD_MLINESTYLE handle should reference a dictionary");
        };
        dictionary
            .entries
            .retain(|(name, _)| !name.eq_ignore_ascii_case("Standard"));
        doc.header.current_multiline_style_handle = Handle::NULL;

        let prepared = prepare_header(&doc, &[], &None);

        assert_eq!(prepared.current_multiline_style_handle, recovery_handle);
    }

    #[test]
    fn test_prepare_header_null_handles_write_produces_valid_dwg() {
        // Simulate bug and verify the written DWG file is still valid
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1015;

        // Zero out all header handles
        doc.header.block_control_handle = Handle::NULL;
        doc.header.layer_control_handle = Handle::NULL;
        doc.header.named_objects_dict_handle = Handle::NULL;

        // Writing should succeed (prepare_header syncs handles)
        let result = DwgWriter::write_to_vec(&doc);
        assert!(
            result.is_ok(),
            "Writing with NULL headers should succeed after sync"
        );
        let bytes = result.unwrap();
        assert!(bytes.len() > 200, "Output should be non-trivial");
    }

    // ── File-level DWG roundtrip tests for 3DSOLID / REGION / BODY ──

    fn make_sat_sample() -> &'static str {
        include_str!("../../../examples/entity_atlas_assets/region.sat")
    }

    /// Write a Solid3D with SAT data to DWG R2000, read back, verify SAT preserved.
    #[test]
    fn test_roundtrip_solid3d_r2000() {
        use crate::entities::solid3d::Solid3D;
        use crate::entities::EntityType;
        use crate::io::dwg::DwgReader;

        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1015;
        let solid = Solid3D::from_sat(make_sat_sample());
        doc.push_entity(EntityType::Solid3D(Box::new(solid)));

        let bytes = DwgWriter::write_to_vec(&doc).expect("write R2000 should succeed");
        assert!(bytes.len() > 200);

        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let doc2 = reader.read().expect("read R2000 should succeed");

        let solids: Vec<&Solid3D> = doc2
            .entities()
            .filter_map(|e| {
                if let EntityType::Solid3D(s) = e {
                    Some(s.as_ref())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(solids.len(), 1, "should have exactly one Solid3D");
        assert!(!solids[0].acis_data.is_binary, "R2000 should use SAT text");
        assert!(
            solids[0].acis_data.sat_data.contains("body"),
            "SAT data must contain 'body'"
        );
        assert!(
            solids[0].acis_data.sat_data.contains("plane-surface"),
            "SAT data must contain 'plane-surface'"
        );
    }

    /// Write a Solid3D with SAT data to DWG R2004, read back, verify SAT preserved.
    #[test]
    fn test_roundtrip_solid3d_r2004() {
        use crate::entities::solid3d::Solid3D;
        use crate::entities::EntityType;
        use crate::io::dwg::DwgReader;

        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1018;
        let solid = Solid3D::from_sat(make_sat_sample());
        doc.push_entity(EntityType::Solid3D(Box::new(solid)));

        let bytes = DwgWriter::write_to_vec(&doc).expect("write R2004 should succeed");
        assert!(bytes.len() > 200);

        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let doc2 = reader.read().expect("read R2004 should succeed");

        let solids: Vec<&Solid3D> = doc2
            .entities()
            .filter_map(|e| {
                if let EntityType::Solid3D(s) = e {
                    Some(s.as_ref())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(solids.len(), 1, "should have exactly one Solid3D");
        assert!(solids[0].acis_data.is_binary, "R2004 stores version-2 SAB");
        assert_eq!(solids[0].acis_data.parse().unwrap().bodies().len(), 1);
    }

    /// Write a Solid3D with SAT data to DWG R2007 (SAB binary format), read back.
    #[test]
    fn test_roundtrip_solid3d_r2007() {
        use crate::entities::solid3d::Solid3D;
        use crate::entities::EntityType;
        use crate::io::dwg::DwgReader;

        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1021;
        let solid = Solid3D::from_sat(make_sat_sample());
        doc.push_entity(EntityType::Solid3D(Box::new(solid)));

        let bytes = DwgWriter::write_to_vec(&doc).expect("write R2007 should succeed");
        assert!(bytes.len() > 200);

        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let doc2 = reader.read().expect("read R2007 should succeed");

        let solids: Vec<&Solid3D> = doc2
            .entities()
            .filter_map(|e| {
                if let EntityType::Solid3D(s) = e {
                    Some(s.as_ref())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(solids.len(), 1, "should have exactly one Solid3D");
        // R2007 should use SAT text format since we provided SAT text —
        // the version in acis_data controls what's written, not the DWG version alone.
        assert!(solids[0].acis_data.has_data(), "should have ACIS data");
    }

    /// Write a Region with SAT data to DWG R2000, read back.
    #[test]
    fn test_roundtrip_region_r2000() {
        use crate::entities::solid3d::Region;
        use crate::entities::EntityType;
        use crate::io::dwg::DwgReader;

        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1015;
        let region = Region::from_sat(make_sat_sample());
        doc.push_entity(EntityType::Region(Box::new(region)));

        let bytes = DwgWriter::write_to_vec(&doc).expect("write R2000 should succeed");

        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let doc2 = reader.read().expect("read R2000 should succeed");

        let regions: Vec<&Region> = doc2
            .entities()
            .filter_map(|e| {
                if let EntityType::Region(r) = e {
                    Some(r.as_ref())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(regions.len(), 1, "should have exactly one Region");
        assert!(regions[0].acis_data.sat_data.contains("body"));
    }

    /// Write a Body with SAT data to DWG R2004, read back.
    #[test]
    fn test_roundtrip_body_r2004() {
        use crate::entities::solid3d::Body;
        use crate::entities::EntityType;
        use crate::io::dwg::DwgReader;

        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1018;
        let body = Body::from_sat(make_sat_sample());
        doc.push_entity(EntityType::Body(Box::new(body)));

        let bytes = DwgWriter::write_to_vec(&doc).expect("write R2004 should succeed");

        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let doc2 = reader.read().expect("read R2004 should succeed");

        let bodies: Vec<&Body> = doc2
            .entities()
            .filter_map(|e| {
                if let EntityType::Body(b) = e {
                    Some(b.as_ref())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(bodies.len(), 1, "should have exactly one Body");
        assert_eq!(bodies[0].acis_data.parse().unwrap().bodies().len(), 1);
    }

    /// Write multiple ACIS entities to a single DWG at R2010, read back all three.
    #[test]
    fn test_roundtrip_mixed_acis_r2010() {
        use crate::entities::solid3d::{Body, Region, Solid3D};
        use crate::entities::EntityType;
        use crate::io::dwg::DwgReader;

        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1024;

        doc.push_entity(EntityType::Solid3D(Box::new(Solid3D::from_sat(make_sat_sample()))));
        doc.push_entity(EntityType::Region(Box::new(Region::from_sat(make_sat_sample()))));
        doc.push_entity(EntityType::Body(Box::new(Body::from_sat(make_sat_sample()))));

        let bytes = DwgWriter::write_to_vec(&doc).expect("write R2010 should succeed");

        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let doc2 = reader.read().expect("read R2010 should succeed");

        let n_solid = doc2
            .entities()
            .filter(|e| matches!(e, EntityType::Solid3D(_)))
            .count();
        let n_region = doc2
            .entities()
            .filter(|e| matches!(e, EntityType::Region(_)))
            .count();
        let n_body = doc2
            .entities()
            .filter(|e| matches!(e, EntityType::Body(_)))
            .count();
        assert_eq!(n_solid, 1, "should have 1 Solid3D");
        assert_eq!(n_region, 1, "should have 1 Region");
        assert_eq!(n_body, 1, "should have 1 Body");

        // Verify data integrity on each
        for e in doc2.entities() {
            match e {
                EntityType::Solid3D(s) => {
                    assert_eq!(s.acis_data.parse().unwrap().bodies().len(), 1)
                }
                EntityType::Region(r) => assert_eq!(r.acis_data.parse().unwrap().bodies().len(), 1),
                EntityType::Body(b) => assert_eq!(b.acis_data.parse().unwrap().bodies().len(), 1),
                _ => {}
            }
        }
    }

    fn constraint_group_document(version: DxfVersion) -> CadDocument {
        use crate::objects::{
            Assoc2dConstraintGroup, AssocAction, AssocConstraintNode, AssocConstraintNodeData,
            AssociativeData, AssociativeObject, ObjectType,
        };

        let mut document = CadDocument::new();
        document.version = version;
        let handle = document.allocate_handle();
        let owner = document.header.named_objects_dict_handle;
        document.objects.insert(
            handle,
            ObjectType::Associative(AssociativeObject {
                handle,
                owner,
                dxf_name: "ASSOC2DCONSTRAINTGROUP".to_string(),
                cpp_class_name: "AcDbAssoc2dConstraintGroup".to_string(),
                data: AssociativeData::ConstraintGroup(Box::new(Assoc2dConstraintGroup {
                    action: AssocAction {
                        class_version: 2,
                        ..Default::default()
                    },
                    version: 2,
                    nodes: vec![
                        AssocConstraintNode {
                            status: 1,
                            connections: vec![7],
                            ..Default::default()
                        },
                        AssocConstraintNode {
                            node_id: 1,
                            class_name: "AcFixedConstraint".to_string(),
                            status: 3,
                            data: AssocConstraintNodeData::Geometrical {
                                owner_id: 0,
                                is_implied: false,
                                is_active: true,
                            },
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                })),
                ..Default::default()
            }),
        );
        document
    }

    fn constraint_group_of(document: &CadDocument) -> &crate::objects::Assoc2dConstraintGroup {
        use crate::objects::{AssociativeData, AssociativeObject, ObjectType};
        document
            .objects
            .values()
            .find_map(|object| match object {
                ObjectType::Associative(AssociativeObject {
                    data: AssociativeData::ConstraintGroup(group),
                    ..
                }) => Some(group),
                _ => None,
            })
            .expect("constraint group should round-trip")
    }

    #[test]
    fn constraint_group_below_r2013_round_trips_without_serialized_root() {
        use crate::objects::{AssocConstraintNode, AssocConstraintNodeData};
        use crate::DwgReader;
        use std::io::Cursor;

        let document = constraint_group_document(DxfVersion::AC1018);
        let decoded = DwgReader::from_stream(Cursor::new(
            DwgWriter::write_to_vec(&document).expect("write DWG"),
        ))
        .read()
        .expect("read DWG");
        let group = constraint_group_of(&decoded);

        assert_eq!(group.nodes.len(), 2);
        assert_eq!(
            group.nodes[0],
            AssocConstraintNode::default(),
            "pre-R2013 layouts serialize no root node; the reader rebuilds a placeholder"
        );
        assert_eq!(group.nodes[1].node_id, 1);
        assert_eq!(group.nodes[1].class_name, "AcFixedConstraint");
        assert_eq!(group.nodes[1].status, 3);
        assert!(matches!(
            group.nodes[1].data,
            AssocConstraintNodeData::Geometrical {
                is_active: true,
                ..
            }
        ));
    }

    #[test]
    fn constraint_group_r2013_plus_round_trips_with_serialized_root() {
        use crate::objects::AssocConstraintNodeData;
        use crate::DwgReader;
        use std::io::Cursor;

        let document = constraint_group_document(DxfVersion::AC1032);
        let decoded = DwgReader::from_stream(Cursor::new(
            DwgWriter::write_to_vec(&document).expect("write DWG"),
        ))
        .read()
        .expect("read DWG");
        let group = constraint_group_of(&decoded);

        assert_eq!(group.nodes.len(), 2);
        assert_eq!(group.nodes[0].node_id, 0);
        assert_eq!(group.nodes[0].status, 1);
        assert_eq!(group.nodes[0].connections, vec![7]);
        assert_eq!(group.nodes[1].class_name, "AcFixedConstraint");
        assert_eq!(group.nodes[1].status, 3);
        assert!(matches!(
            group.nodes[1].data,
            AssocConstraintNodeData::Geometrical {
                is_active: true,
                ..
            }
        ));
    }

    /// A 2010+ document with one visual style whose property bag is
    /// `properties` and whose extension dictionary holds an RTVS round-trip
    /// record under `ACAD_XREC_ROUNDTRIP`. Returns the document, the style
    /// and the record.
    fn visual_style_with_roundtrip_record(
        properties: Vec<crate::objects::VisualStyleProperty>,
    ) -> (CadDocument, Handle, Handle) {
        use crate::objects::{ObjectType, VisualStyle, XRecordEntry, XRecordValue};
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let mut style = VisualStyle::new();
        style.handle = doc.allocate_handle();
        style.owner = doc.header.named_objects_dict_handle;
        style.properties = properties;
        let handle = style.handle;
        doc.objects.insert(handle, ObjectType::VisualStyle(style));
        let record = doc.ensure_xrecord(handle, "ACAD_XREC_ROUNDTRIP");
        let dictionary = doc.extension_dictionary_handle(handle);
        assert!(dictionary.is_some());
        if let Some(ObjectType::VisualStyle(style)) = doc.objects.get_mut(&handle) {
            style.xdictionary_handle = dictionary;
        }
        match doc.objects.get_mut(&record) {
            Some(ObjectType::XRecord(xrecord)) => {
                xrecord.entries = vec![
                    XRecordEntry::new(102, XRecordValue::String("RTVSPropertyOp0".to_string())),
                    XRecordEntry::new(70, XRecordValue::Int16(1)),
                ];
            }
            other => panic!("no round-trip record: {other:?}"),
        }
        (doc, handle, record)
    }

    fn legacy_style_with_sparse_record(version: DxfVersion) -> (CadDocument, Handle) {
        use crate::objects::{VisualStyle, XRecordEntry, XRecordValue};
        let (mut doc, handle, _) =
            visual_style_with_roundtrip_record(VisualStyle::new().legacy_properties());
        doc.version = version;
        doc.dwg_source_version = Some(version);
        let record = doc.xrecord_mut(handle, "ACAD_XREC_ROUNDTRIP").unwrap();
        // A selector beyond the property bag is still part of the file.
        record.entries.extend([
            XRecordEntry::new(102, XRecordValue::String("RTVSPropertyOp62".into())),
            XRecordEntry::new(70, XRecordValue::Int16(0)),
        ]);
        crate::objects::restore_visual_style_roundtrip(&mut doc);
        (doc, handle)
    }

    #[test]
    fn legacy_visual_style_keeps_the_source_record_on_an_unrelated_save() {
        for version in [DxfVersion::AC1018, DxfVersion::AC1021] {
            let (mut doc, handle) = legacy_style_with_sparse_record(version);
            let before = doc.xrecord(handle, "ACAD_XREC_ROUNDTRIP").unwrap().entries.clone();
            crate::objects::store_visual_style_roundtrip(&mut doc);
            let saved = doc.xrecord(handle, "ACAD_XREC_ROUNDTRIP").unwrap();
            assert_eq!(saved.entries.len(), before.len());
            assert_eq!(saved.entries, before);
        }
    }

    #[test]
    fn legacy_visual_style_still_serializes_edited_flags_and_values() {
        use crate::objects::{ObjectType, VisualStylePropertyValue};
        for edit_flag in [false, true] {
            let (mut doc, handle) = legacy_style_with_sparse_record(DxfVersion::AC1021);
            let Some(ObjectType::VisualStyle(style)) = doc.objects.get_mut(&handle) else {
                panic!("missing visual style");
            };
            if edit_flag {
                style.properties[4].enabled = 0;
            } else {
                style.properties[28].value = VisualStylePropertyValue::Bool(true);
            }
            let expected = style.properties.clone();
            crate::objects::store_visual_style_roundtrip(&mut doc);
            let mut decoded = crate::objects::VisualStyle::new();
            decoded.properties = decoded.legacy_properties();
            let record = doc.xrecord(handle, "ACAD_XREC_ROUNDTRIP").unwrap();
            assert!(decoded.restore_post_2010_properties(&record.entries));
            assert_eq!(decoded.properties[4].enabled, expected[4].enabled);
            assert_eq!(decoded.properties[28], expected[28]);
        }
    }

    #[test]
    fn visual_style_roundtrip_record_of_a_style_with_its_own_values_is_kept() {
        // A style that holds its 2010+ property bag itself (as one read from a
        // 2010+ file does) next to a round-trip record the file holds: the
        // record is the file's own data, not a stand-in for the bag.
        let style = crate::objects::VisualStyle::new();
        let mut properties = style.core_properties();
        properties.extend(style.extended_properties());
        assert!(properties.len() >= 58);
        let (doc, _, record) = visual_style_with_roundtrip_record(properties);
        let mut prepared = std::borrow::Cow::Borrowed(&doc);
        prepare_roundtrip_records(&mut prepared);
        assert!(
            prepared.objects.contains_key(&record),
            "the round-trip record was dropped"
        );
    }

    #[test]
    fn visual_style_roundtrip_record_the_values_were_restored_from_is_folded() {
        // A pre-2010 style (24 properties) whose 2010+ values come from its
        // round-trip record: a 2010+ write holds them in the style itself, so
        // the record is folded away.
        use crate::objects::ObjectType;
        let style = crate::objects::VisualStyle::new();
        let properties: Vec<_> = style.core_properties().into_iter().take(24).collect();
        let (mut doc, handle, record) = visual_style_with_roundtrip_record(properties);
        crate::objects::restore_visual_style_roundtrip(&mut doc);
        match doc.objects.get(&handle) {
            Some(ObjectType::VisualStyle(style)) => assert!(style.properties.len() >= 58),
            other => panic!("no visual style: {other:?}"),
        }
        let mut prepared = std::borrow::Cow::Borrowed(&doc);
        prepare_roundtrip_records(&mut prepared);
        assert!(
            !prepared.objects.contains_key(&record),
            "the round-trip record was kept"
        );
    }
}
