//! DXF writer module

mod binary_writer;
mod r12;
mod section_writer;
mod stream_writer;
mod text_writer;

pub use binary_writer::DxfBinaryWriter;
pub use section_writer::SectionWriter;
pub use stream_writer::{value_type_for_code, DxfStreamWriter, DxfStreamWriterExt};
pub use text_writer::DxfTextWriter;

use crate::document::CadDocument;
use crate::entities::EntityType;
use crate::error::Result;
use crate::objects::ObjectType;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// The class-body streams of a toolset record read from DWG, as a DXF proxy
/// carries them.
pub(crate) struct ToolsetStreams {
    pub type_code: i16,
    pub source: crate::types::DxfVersion,
    pub payload: crate::objects::ProxyPayload,
    pub text_payload: crate::objects::ProxyPayload,
    pub object_ids: Vec<crate::objects::ProxyObjectReference>,
    /// Reactors and extension dictionary in the record's own header (of an
    /// object; empty for an entity, whose common data holds them).
    pub reactors: Vec<crate::types::Handle>,
    pub xdictionary_handle: Option<crate::types::Handle>,
}

/// The streams of a toolset record's DWG body after its common data. `None`
/// for a record without a DWG body, one that does not read or names another
/// handle, and one with a string stream when `target` is a DXF before 2007,
/// which cannot frame it.
pub(crate) fn toolset_streams(
    raw: Option<&[u8]>,
    handle_bits: i64,
    source: Option<crate::types::DxfVersion>,
    handle: crate::types::Handle,
    entity: bool,
    target: crate::types::DxfVersion,
) -> Option<ToolsetStreams> {
    use crate::io::dwg::dwg_stream_readers::object_reader::{entities::read_proxy_payload, DwgObjectReader};
    use crate::types::DxfVersion;
    let (raw, source) = (raw?, source?);
    if source < DxfVersion::AC1012 {
        return None;
    }
    let objects = DwgObjectReader::new(Vec::new(), source, std::collections::HashMap::new()).ok()?;
    let (type_code, mut reader) = objects.read_raw_record(raw, handle_bits).ok()?;
    let (mut reactors, mut xdictionary_handle) = (Vec::new(), None);
    let read = if entity {
        objects.read_common_entity_data(&mut reader, type_code).common.handle
    } else {
        let header = objects.read_common_non_entity_data(&mut reader, type_code);
        reactors = header.reactors.iter().copied().map(crate::types::Handle::from).collect();
        xdictionary_handle = header.xdictionary_handle.map(crate::types::Handle::from);
        header.common.handle
    };
    reader.check_error().ok()?;
    if type_code <= 0 || read != handle.value() {
        return None;
    }
    reader.set_ref_handle(read);
    let (payload, text_payload, object_ids) = read_proxy_payload(&mut reader, read);
    reader.check_error().ok()?;
    if target < DxfVersion::AC1021 && text_payload.bit_count != 0 {
        return None;
    }
    Some(ToolsetStreams { type_code, source, payload, text_payload, object_ids, reactors, xdictionary_handle })
}

/// The streams of an object only its application can read, kept as its DWG
/// record: what an `ACAD_PROXY_OBJECT` carries of it. `None` for any other
/// object, and for one of the CAD program's own classes.
pub(crate) fn application_object_streams(
    document: &CadDocument,
    object: &ObjectType,
    target: crate::types::DxfVersion,
) -> Option<ToolsetStreams> {
    let ObjectType::Unknown {
        type_name,
        handle,
        raw_dxf_codes: None,
        raw_dwg_data,
        raw_dwg_handle_bits,
        raw_dwg_version,
        ..
    } = object
    else {
        return None;
    };
    if !document.classes.get_by_name(type_name)?.is_from_application() {
        return None;
    }
    toolset_streams(raw_dwg_data.as_deref(), *raw_dwg_handle_bits, *raw_dwg_version, *handle, false, target)
}

/// A toolset entity with no DXF class body, no cached proxy graphics, and no
/// DWG body a proxy entity can carry to `target`. The DXF writer leaves it
/// out and continues with the rest of the drawing.
pub(crate) fn dxf_skips_aec_entity(entity: &EntityType, target: crate::types::DxfVersion) -> bool {
    if let EntityType::RasterImage(image) = entity {
        return image.stored_class.is_some()
            && image.common.graphic_data.as_deref().is_none_or(|g| g.is_empty());
    }
    let EntityType::Extended(entity) = entity else {
        return false;
    };
    let Some((_, data)) = entity.data.toolset_record() else {
        return false;
    };
    data.raw_dxf_codes.is_none()
        && entity
            .common
            .graphic_data
            .as_deref()
            .is_none_or(|graphics| graphics.is_empty())
        && toolset_streams(
            data.raw_dwg_data.as_deref(),
            data.dwg_handle_bits,
            data.dwg_source_version,
            entity.common.handle,
            true,
            target,
        )
        .is_none()
}

/// A toolset object with no DXF class body and no DWG body a proxy object
/// can carry to `target`.
pub(crate) fn dxf_skips_toolset_object(object: &crate::classes::ToolsetObject, target: crate::types::DxfVersion) -> bool {
    object.raw_dxf_codes.is_none()
        && toolset_streams(
            object.raw_dwg_data.as_deref(),
            object.raw_dwg_handle_bits,
            object.raw_dwg_version,
            object.handle,
            false,
            target,
        )
        .is_none()
}

/// Discards the output and counts the records (group 0) written in the
/// BLOCKS, ENTITIES and OBJECTS sections, keyed by upper-case DXF name.
#[derive(Default)]
struct ClassCountWriter {
    counts: std::collections::HashMap<String, i32>,
    section_start: bool,
    counting: bool,
}

impl DxfStreamWriter for ClassCountWriter {
    fn write_string(&mut self, code: i32, value: &str) -> Result<()> {
        if code == 2 && self.section_start {
            self.counting = matches!(value, "BLOCKS" | "ENTITIES" | "OBJECTS");
        }
        if code == 0 {
            self.section_start = value == "SECTION";
            if value == "ENDSEC" {
                self.counting = false;
            } else if self.counting {
                *self.counts.entry(value.to_ascii_uppercase()).or_insert(0) += 1;
            }
        } else if code != 2 {
            self.section_start = false;
        }
        Ok(())
    }
    fn write_xrecord_string(&mut self, code: i32, value: &str) -> Result<()> {
        self.write_string(code, value)
    }
    fn write_byte(&mut self, _: i32, _: u8) -> Result<()> {
        Ok(())
    }
    fn write_i16(&mut self, _: i32, _: i16) -> Result<()> {
        Ok(())
    }
    fn write_i32(&mut self, _: i32, _: i32) -> Result<()> {
        Ok(())
    }
    fn write_i64(&mut self, _: i32, _: i64) -> Result<()> {
        Ok(())
    }
    fn write_double(&mut self, _: i32, _: f64) -> Result<()> {
        Ok(())
    }
    fn write_bool(&mut self, _: i32, _: bool) -> Result<()> {
        Ok(())
    }
    fn write_handle(&mut self, _: i32, _: crate::types::Handle) -> Result<()> {
        Ok(())
    }
    fn write_binary(&mut self, _: i32, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

/// One record a DXF save does not write, or writes in another form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DxfOmission {
    /// Handle of the skipped record.
    pub handle: crate::types::Handle,
    /// DXF class name, such as `AEC_WALL` or `AEC_WALL_STYLE`.
    pub name: String,
    /// Why the record was left out.
    pub reason: String,
}

/// Toolset records this writer will leave out of a DXF that is not R12.
///
/// Records with proxy graphics or a DWG body a proxy can carry are written
/// as `ACAD_PROXY_ENTITY` or `ACAD_PROXY_OBJECT` and are not listed, unless
/// that body refers to a record the DXF leaves out. Records with a stored DXF
/// class body are written as that class. R12 has no proxy entity, so an R12
/// save still fails while any toolset record remains.
pub(crate) fn aec_omissions(
    document: &CadDocument,
    target: crate::types::DxfVersion,
) -> Vec<DxfOmission> {
    let mut sink = ClassCountWriter::default();
    let mut section = SectionWriter::new(&mut sink, 0, 0);
    section.set_version(target);
    section.build_valid_handles(document);
    let kept = section.valid_handles();
    let target = SectionWriter::<ClassCountWriter>::writable_version(target);
    let reason = |unreadable: bool| {
        if unreadable {
            "no DXF body, proxy graphics, or readable DWG body"
        } else {
            "its DWG body refers to a record the DXF leaves out"
        }
        .to_string()
    };
    let mut omitted = Vec::new();
    for entity in document.entities() {
        let handle = entity.common().handle;
        let name = match entity {
            EntityType::RasterImage(image) => image.stored_class.as_deref().map(|class| class.dxf_name.clone()),
            EntityType::Extended(entity) => entity.data.toolset_record().map(|(_, data)| data.dxf_name.clone()),
            _ => None,
        };
        let Some(name) = name else {
            continue;
        };
        if kept.contains(&handle) {
            continue;
        }
        omitted.push(DxfOmission {
            handle,
            name,
            reason: reason(dxf_skips_aec_entity(entity, target)),
        });
    }
    for (handle, object) in crate::document::in_key_order(&document.objects) {
        let Some((_, object)) = object.toolset_record() else {
            continue;
        };
        if kept.contains(handle) {
            continue;
        }
        omitted.push(DxfOmission {
            handle: *handle,
            name: object.dxf_name.clone(),
            reason: reason(dxf_skips_toolset_object(object, target)),
        });
    }
    omitted
}

/// An angle in degrees for a DXF angle group, chosen so the reader's
/// `to_radians` gives back exactly `radians`. A plain `to_degrees` can land
/// one representable step off that value, and the angle then reads back
/// changed by one ULP.
pub(crate) fn degrees(radians: f64) -> f64 {
    let degrees = radians.to_degrees();
    if !degrees.is_finite() || degrees.to_radians() == radians {
        return degrees;
    }
    let (mut down, mut up) = (degrees, degrees);
    for _ in 0..4 {
        up = up.next_up();
        if up.to_radians() == radians {
            return up;
        }
        down = down.next_down();
        if down.to_radians() == radians {
            return down;
        }
    }
    degrees
}

/// DXF file writer
pub struct DxfWriter<'a> {
    document: &'a CadDocument,
    /// Whether to write binary DXF format
    pub binary: bool,
    /// Explicit target version; `None` writes the document's own version.
    version: Option<crate::types::DxfVersion>,
    /// Decimal places of the real values of an ASCII file; `None` writes
    /// as many as round-trip.
    precision: Option<u8>,
    xref_layer_links: bool,
}

impl<'a> DxfWriter<'a> {
    /// Create a new DXF writer for ASCII output
    pub fn new(document: &'a CadDocument) -> Self {
        Self {
            document,
            binary: false,
            version: None,
            precision: None,
            xref_layer_links: false,
        }
    }

    /// Create a new DXF writer for binary output
    pub fn new_binary(document: &'a CadDocument) -> Self {
        Self {
            document,
            binary: true,
            version: None,
            precision: None,
            xref_layer_links: false,
        }
    }

    /// Preserve dependent layers' external block handles in a private XRECORD
    /// (ASCII or binary DXF, R2000 and later). Off by default. Pair with
    /// [`DxfReader::with_xref_layer_links`](super::DxfReader::with_xref_layer_links).
    /// Other editors can ignore or discard this record. Invalid targets and a
    /// pre-existing reserved key cause an error before the destination is opened.
    pub fn with_xref_layer_links(mut self) -> Self {
        self.xref_layer_links = true;
        self
    }

    /// Write the document as `version` instead of its own version.
    ///
    /// Requesting [`DxfVersion::AC1009`](crate::types::DxfVersion::AC1009)
    /// produces a genuine R12 file (no handles, no CLASSES/OBJECTS sections,
    /// newer entities converted to R12 entities). A document that
    /// merely *carries* `AC1009` without this call keeps being written as R13,
    /// because the R13 structure preserves everything the document holds.
    pub fn with_version(mut self, version: crate::types::DxfVersion) -> Self {
        self.version = Some(version);
        self
    }

    /// Write the real values of an ASCII file rounded to `places` decimal
    /// places (0 to 16), the accuracy a DXF save asks for. A binary file
    /// keeps every value exactly.
    pub fn with_precision(mut self, places: u8) -> Self {
        self.precision = Some(places.min(16));
        self
    }

    /// Set whether to write binary format
    pub fn set_binary(&mut self, binary: bool) {
        self.binary = binary;
    }

    /// Arch records a non-R12 save leaves out. Empty when the target is R12,
    /// because that save fails instead of omitting them.
    pub fn omitted_aec_records(&self) -> Vec<DxfOmission> {
        if self.version == Some(crate::types::DxfVersion::AC1009) {
            return Vec::new();
        }
        aec_omissions(
            self.document,
            SectionWriter::<ClassCountWriter>::writable_version(self.version.unwrap_or(self.document.version)),
        )
    }

    /// Objects kept only as their DWG record that this writer leaves out: a
    /// class of the CAD program that is not decoded, and an application's
    /// object whose record does not read or refers to a record the DXF leaves
    /// out. An application's other objects are written as `ACAD_PROXY_OBJECT`.
    pub fn omitted_opaque_objects(&self) -> Vec<DxfOmission> {
        let mut sink = ClassCountWriter::default();
        let mut section = SectionWriter::new(&mut sink, 0, 0);
        section.set_version(self.version.unwrap_or(self.document.version));
        section.build_valid_handles(self.document);
        let kept = section.valid_handles();
        crate::document::in_key_order(&self.document.objects)
            .into_iter()
            .filter(|(handle, _)| !kept.contains(handle))
            .filter_map(|(handle, object)| match object {
                ObjectType::Unknown { type_name, raw_dxf_codes: None, .. } => Some(DxfOmission {
                    handle: *handle,
                    name: type_name.clone(),
                    reason: "no DXF body, and no DWG record a proxy object can carry".to_string(),
                }),
                _ => None,
            })
            .collect()
    }

    /// Proxy objects read from DXF whose stored data cannot be decoded back
    /// into DXF groups. The save writes each as binary data (`70 0`) instead
    /// of the DXF-format data (`70 1`) it was read as.
    pub fn proxy_format_substitutions(&self) -> Vec<DxfOmission> {
        if self.version == Some(crate::types::DxfVersion::AC1009) {
            return Vec::new();
        }
        self.document
            .objects
            .iter()
            .filter_map(|(handle, object)| match object {
                ObjectType::ProxyObject(proxy)
                    if proxy.from_dxf
                        && proxy.dxf_data.is_empty()
                        && super::proxy_dxf_filer::decode_proxy_dxf_data(
                            &proxy.payload,
                            &proxy.text_payload,
                            &proxy.object_ids,
                        )
                        .is_err() =>
                {
                    Some(DxfOmission {
                        handle: *handle,
                        name: "ACAD_PROXY_OBJECT".to_string(),
                        reason: "its DXF-format data does not decode; written as binary data (70 0)"
                            .to_string(),
                    })
                }
                _ => None,
            })
            .collect()
    }

    /// Write to a file
    pub fn write_to_file<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        self.write_with(|| Ok(BufWriter::new(File::create(path)?)))
    }

    /// Write to any writer
    pub fn write_to_writer<W: Write>(&self, writer: W) -> Result<()> {
        self.write_with(|| Ok(writer))
    }

    fn write_with<W: Write>(&self, open: impl FnOnce() -> Result<W>) -> Result<()> {
        self.validate_aec_records()?;
        let output_version = self.output_version();
        if self.xref_layer_links
            && (self.version == Some(crate::types::DxfVersion::AC1009)
                || output_version < crate::types::DxfVersion::AC1015)
        {
            return Err(crate::error::DxfError::UnsupportedVersion(
                "XREF layer links require R2000 or later DXF output".into(),
            ));
        }
        if self.version == Some(crate::types::DxfVersion::AC1009) {
            return self.write_r12(open()?);
        }
        for (handle, object) in crate::document::in_key_order(&self.document.objects) {
            if let ObjectType::Unknown {
                type_name,
                raw_dxf_codes: None,
                ..
            } = object
            {
                if crate::objects::associative_canonical_name(type_name) == "ASSOC2DCONSTRAINTGROUP"
                {
                    return Err(crate::error::DxfError::NotImplemented(format!(
                        "Cannot export undecoded constraint group {type_name} at handle {handle} to DXF; save as the source DWG version to preserve its payload"
                    )));
                }
            }
        }
        // BricsCAD's binary DXF importer rejects the R2000/R2004 headers even
        // when their records are otherwise valid.  The same records are
        // accepted as R2010 binary DXF, whose strings are UTF-8.  Keep this
        // compatibility promotion local to binary output; ASCII and DWG
        // continue to preserve the requested legacy version and code page.
        // Validate the optional record before truncating a file or writing a
        // binary sentinel. Both encodings share the same prepared document.
        let prepared = self.prepare_dxf(output_version)?;
        let writer = open()?;
        let encoding = if output_version < crate::types::DxfVersion::AC1021 {
            crate::io::dxf::code_page::encoding_from_code_page(&self.document.header.code_page)
        } else {
            None
        };
        if self.binary {
            let mut stream_writer = DxfBinaryWriter::new(writer)?;
            if let Some(encoding) = encoding {
                stream_writer.set_encoding(encoding);
            }
            self.write_prepared_dxf(&mut stream_writer, &prepared, output_version)?;
            stream_writer.flush()?;
        } else {
            let mut stream_writer = DxfTextWriter::new(writer);
            if let Some(places) = self.precision {
                stream_writer.set_precision(places);
            }
            if let Some(encoding) = encoding {
                stream_writer.set_encoding(encoding);
            } else if output_version < crate::types::DxfVersion::AC1021 {
                stream_writer.set_legacy_utf8();
            }
            self.write_prepared_dxf(&mut stream_writer, &prepared, output_version)?;
            stream_writer.flush()?;
        }
        Ok(())
    }

    fn validate_aec_records(&self) -> Result<()> {
        if self.version != Some(crate::types::DxfVersion::AC1009) {
            return Ok(());
        }
        let reason = "R12 does not support toolset classes";
        for entity in self.document.entities() {
            if let EntityType::Extended(entity) = entity {
                if let Some((toolset, data)) = entity.data.toolset_record() {
                    return Err(crate::error::DxfError::NotImplemented(format!(
                        "Cannot export {} entity {} at handle {} to DXF: {reason}; save as the source DWG version to preserve its payload",
                        toolset.name(), data.dxf_name, entity.common.handle,
                    )));
                }
            }
        }
        for (_, object) in crate::document::in_key_order(&self.document.objects) {
            if let Some((toolset, object)) = object.toolset_record() {
                return Err(crate::error::DxfError::NotImplemented(format!(
                    "Cannot export {} object {} at handle {} to DXF: {reason}; save as the source DWG version to preserve its payload",
                    toolset.name(), object.dxf_name, object.handle,
                )));
            }
        }
        Ok(())
    }

    /// Write to a byte vector (useful for testing)
    pub fn write_to_vec(&self) -> Result<Vec<u8>> {
        // Pre-allocate based on entity count: ~512 bytes per entity is a reasonable estimate
        let entity_count = self.document.entities().count();
        let estimated = (entity_count + 64) * 512;
        let mut buffer = Vec::with_capacity(estimated);
        self.write_to_writer(&mut buffer)?;
        Ok(buffer)
    }

    fn prepare_dxf(
        &self,
        output_version: crate::types::DxfVersion,
    ) -> Result<std::borrow::Cow<'_, CadDocument>> {
        let mut prepared = crate::io::loft_parameters::prepared(self.document);
        // DXF and DWG share the same ownership graph. Repair table-backed
        // entities before either writer snapshots handles, otherwise an
        // ACAD_TABLE can emit a null/nonexistent block-record pointer.
        crate::io::dwg::dwg_writer::prepare_database_references(&mut prepared);
        crate::io::dwg::dwg_writer::prepare_xdata_apps(&mut prepared);
        // An in-place table rename leaves the entry keyed under its old name,
        // so entity layer/linetype lookups miss and reference a name the
        // written table no longer defines (issue #80).
        crate::io::dwg::dwg_writer::prepare_table_keys(&mut prepared);
        // Table entries added after the document was built or read
        // (`Layer::new` + `layers.add`, `AppId::new` + `app_ids.add`) still
        // carry NULL handles. Written as they are, each becomes a `5 / 0`
        // record, a duplicate of the others, and each also claims the root
        // dictionary (owned by NULL) as its extension dictionary. Assign them
        // on the output copy, as the DWG writer does.
        if prepared.has_null_table_entries() {
            prepared.to_mut().assign_table_entry_handles();
        }
        crate::io::dwg::dwg_writer::prepare_active_viewport_elevation(&mut prepared);
        crate::objects::prepare_table_style_cell_maps(&mut prepared);
        crate::objects::prepare_table_style_templates(&mut prepared, true);
        if output_version >= crate::types::DxfVersion::AC1021 {
            crate::objects::prepare_table_entity_roundtrip(&mut prepared);
        }
        crate::objects::prepare_table_recompose_data(&mut prepared);
        // Before R2018 a multiline attribute is written the way AutoCAD
        // down-saves it: one line per attribute plus an ACAD_MLATT record.
        if (crate::types::DxfVersion::AC1015..crate::types::DxfVersion::AC1032)
            .contains(&output_version)
            && super::multiline_attributes::has_multiline_attributes(&prepared)
        {
            super::multiline_attributes::split(prepared.to_mut());
        }
        super::multiline_attributes::drop_line_dictionaries(&mut prepared);
        if self.xref_layer_links {
            super::xref_layer_links::prepare(&mut prepared)?;
        }
        Ok(prepared)
    }

    fn write_prepared_dxf<W: DxfStreamWriter>(
        &self,
        writer: &mut W,
        document: &CadDocument,
        output_version: crate::types::DxfVersion,
    ) -> Result<()> {
        // CLASSES precedes the records it counts, so count what a dry run
        // writes. The stored counts are 0 for new drawings and stale after
        // edits.
        let class_counts = if output_version >= crate::types::DxfVersion::AC1018 {
            let mut counter = ClassCountWriter::default();
            self.write_sections(&mut counter, document, output_version, None)?;
            Some(counter.counts)
        } else {
            None
        };
        self.write_sections(writer, document, output_version, class_counts)
    }

    fn write_sections<W: DxfStreamWriter>(
        &self,
        writer: &mut W,
        document: &CadDocument,
        output_version: crate::types::DxfVersion,
        class_counts: Option<std::collections::HashMap<String, i32>>,
    ) -> Result<()> {
        let handle_start = compute_max_handle(document);
        // Count against the version actually emitted, not the one the document
        // was loaded as, so the handle budget matches what the writer produces.
        let extra_handles = count_extra_handles(
            document,
            SectionWriter::<W>::writable_version(output_version),
        );
        let handle_seed = handle_start + extra_handles + 1;
        let mut section_writer = SectionWriter::new(writer, handle_start, handle_seed);
        section_writer.set_version(output_version);
        section_writer.build_valid_handles(document);
        section_writer.keep_empty_hatch_flags(self.document);
        section_writer.gather_owned_dictionaries(document);
        if let Some(counts) = class_counts {
            section_writer.set_class_instance_counts(counts);
        }

        // Write all sections
        section_writer.write_header(document)?;
        section_writer.write_classes(document)?;
        section_writer.write_tables(document)?;
        section_writer.write_blocks(document)?;
        section_writer.write_entities(document)?;
        section_writer.write_objects(document)?;
        section_writer.write_acdsdata()?;
        section_writer.write_thumbnail(document)?;

        // Write EOF
        writer.write_string(0, "EOF")?;

        Ok(())
    }

    fn output_version(&self) -> crate::types::DxfVersion {
        let version = self.version.unwrap_or(self.document.version);
        if self.binary && version < crate::types::DxfVersion::AC1021 {
            crate::types::DxfVersion::AC1024
        } else {
            version
        }
    }

    /// Genuine R12 output (see [`DxfWriter::with_version`]).
    fn write_r12<W: Write>(&self, writer: W) -> Result<()> {
        let encoding =
            crate::io::dxf::code_page::encoding_from_code_page(&self.document.header.code_page);
        if self.binary {
            let mut stream_writer = DxfBinaryWriter::new(writer)?;
            stream_writer.set_short_codes();
            if let Some(encoding) = encoding {
                stream_writer.set_encoding(encoding);
            }
            r12::write_r12(&mut stream_writer, self.document)?;
            return stream_writer.flush();
        }
        let mut stream_writer = DxfTextWriter::new(writer);
        if let Some(places) = self.precision {
            stream_writer.set_precision(places);
        }
        if let Some(encoding) = encoding {
            stream_writer.set_encoding(encoding);
        } else {
            stream_writer.set_legacy_utf8();
        }
        r12::write_r12(&mut stream_writer, self.document)?;
        stream_writer.flush()?;
        Ok(())
    }

    /// Get a reference to the document
    pub fn document(&self) -> &CadDocument {
        &self.document
    }
}

fn count_extra_handles(document: &CadDocument, version: crate::types::DxfVersion) -> u64 {
    let mut count = 0u64;

    for entity in document.entities() {
        match entity {
            EntityType::Polyline(polyline) => {
                // Vertices + SEQEND all use allocate_handle()
                count += polyline.vertices.len() as u64 + 1;
            }
            EntityType::Polyline2D(polyline) => {
                // Plain 2D polylines down-save as LWPOLYLINE for R2000+,
                // which emits no child records (see SectionWriter).
                if version >= crate::types::DxfVersion::AC1015
                    && section_writer::polyline2d_downsaves_to_lwpolyline(polyline)
                {
                    continue;
                }
                // Kept VERTEX/SEQEND handles are reused; only missing ones are allocated
                count += polyline.vertices.iter().filter(|v| v.handle.is_null()).count() as u64;
                if polyline.seqend_handle.is_none_or(|h| h.is_null()) {
                    count += 1;
                }
            }
            EntityType::Polyline3D(polyline) => {
                for vertex in &polyline.vertices {
                    if vertex.handle.is_null() {
                        count += 1;
                    }
                }
                if polyline.seqend_handle.is_none_or(|h| h.is_null()) {
                    count += 1;
                }
            }
            EntityType::PolyfaceMesh(mesh) => {
                for vertex in &mesh.vertices {
                    if vertex.common.handle.is_null() {
                        count += 1;
                    }
                }
                for face in &mesh.faces {
                    if face.common.handle.is_null() {
                        count += 1;
                    }
                }
                if mesh.seqend_handle.is_none() {
                    count += 1;
                }
            }
            EntityType::PolygonMesh(mesh) => {
                for vertex in &mesh.vertices {
                    if vertex.common.handle.is_null() {
                        count += 1;
                    }
                }
                if mesh.seqend_handle.is_none_or(|h| h.is_null()) {
                    count += 1;
                }
            }
            EntityType::Insert(insert) => {
                if insert.has_attributes() {
                    count += insert
                        .attributes
                        .iter()
                        .filter(|attribute| attribute.common.handle.is_null())
                        .count() as u64;
                    // SEQEND for attribute sequence
                    count += 1;
                }
            }
            _ => {}
        }
    }

    // Count SortEntitiesTable sort entries (allocate_handle used for each)
    #[expect(clippy::iter_over_hash_type, reason = "a sum")]
    for obj in document.objects.values() {
        if let ObjectType::SortEntitiesTable(table) = obj {
            count += table.len() as u64;
        }
    }

    // Null layer handles are allocated while writing the LAYER table.
    count += document
        .layers
        .iter()
        .filter(|layer| layer.handle.is_null())
        .count() as u64;

    count
}

/// Compute the true maximum handle across all document objects.
/// Returns max_handle + 1 (the first safe handle to allocate).
/// This is needed because DWG-loaded documents may have next_handle
/// below some object handles (DWG reader doesn't call resolve_references).
fn compute_max_handle(document: &CadDocument) -> u64 {
    let mut max = document.next_handle();

    for entity in document.entities() {
        let h = entity.common().handle.value();
        if h >= max {
            max = h + 1;
        }
        if let EntityType::PolygonMesh(mesh) = entity {
            for child in mesh.child_handles() {
                max = max.max(child.value().saturating_add(1));
            }
        }
        if let EntityType::Insert(insert) = entity {
            for attribute in &insert.attributes {
                max = max.max(attribute.common.handle.value().saturating_add(1));
            }
        }
    }
    #[expect(clippy::iter_over_hash_type, reason = "takes a maximum")]
    for (handle, _) in &document.objects {
        let h = handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for br in document.block_records.iter() {
        let h = br.handle.value();
        if h >= max {
            max = h + 1;
        }
        for eh in &br.entity_handles {
            let h = eh.value();
            if h >= max {
                max = h + 1;
            }
        }
        // BLOCK/ENDBLK markers are excluded from document.entities(), so scan
        // their handles here explicitly to avoid re-issuing them.
        let h = br.block_entity_handle.value();
        if h >= max {
            max = h + 1;
        }
        let h = br.block_end_handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for r in document.layers.iter() {
        let h = r.handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for r in document.line_types.iter() {
        let h = r.handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for r in document.text_styles.iter() {
        let h = r.handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for r in document.dim_styles.iter() {
        let h = r.handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for r in document.app_ids.iter() {
        let h = r.handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for r in document.views.iter() {
        let h = r.handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for r in document.vports.iter() {
        let h = r.handle.value();
        if h >= max {
            max = h + 1;
        }
    }
    for r in document.ucss.iter() {
        let h = r.handle.value();
        if h >= max {
            max = h + 1;
        }
    }

    max
}

/// Convenience function to write a document to a file
pub fn write_dxf<P: AsRef<Path>>(document: &CadDocument, path: P) -> Result<()> {
    let writer = DxfWriter::new(document);
    writer.write_to_file(path)
}

/// Convenience function to write a document to a binary DXF file
pub fn write_binary_dxf<P: AsRef<Path>>(document: &CadDocument, path: P) -> Result<()> {
    let writer = DxfWriter::new_binary(document);
    writer.write_to_file(path)
}
