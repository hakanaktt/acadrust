//! DXF file reader

mod binary_reader;
mod section_reader;
mod stream_reader;
mod text_reader;

pub use binary_reader::DxfBinaryReader;
pub use stream_reader::DxfStreamReader;
use stream_reader::XDataRecorder;
pub use text_reader::DxfTextReader;

use section_reader::SectionReader;

use crate::document::CadDocument;
use crate::entities::solid3d::AcisVersion;
use crate::entities::EntityType;
use crate::error::{DxfError, Result};
use crate::io::read::{push_read_diagnostic, ReadDiagnostic, ReadStage, SourceFormat};
use crate::tables::TableEntry;
use crate::types::Handle;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

/// Configuration for the DXF reader.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Default)]
pub struct DxfReaderConfiguration {
    /// When `true`, parse errors within individual entities/objects/sections
    /// are caught and reported as notifications instead of aborting the read.
    ///
    /// Default: `false` (strict mode — errors propagate).
    pub failsafe: bool,

    /// Default encoding to use for non-UTF8 strings if the DXF file does not
    /// specify it via $DWGCODEPAGE.
    ///
    /// Only applies to DXF versions prior to AC1021 (ACAD 2007).
    pub default_encoding: Option<String>,
}


/// DXF file reader
pub struct DxfReader {
    reader: Box<dyn DxfStreamReader>,
    config: DxfReaderConfiguration,
    /// Estimated entity count based on stream size (used for pre-allocation).
    estimated_entities: usize,
    source_path: Option<String>,
}

impl DxfReader {
    /// Create a new DXF reader from any reader
    pub fn from_reader<R: Read + Seek + 'static>(reader: R) -> Result<Self> {
        let mut buf_reader = BufReader::with_capacity(64 * 1024, reader);

        // Estimate entity count from stream size (~300 bytes per entity on average)
        let stream_size = buf_reader.seek(std::io::SeekFrom::End(0)).unwrap_or(0);
        buf_reader.seek(std::io::SeekFrom::Start(0))?;
        let estimated_entities = (stream_size as usize / 300).max(16);

        // Detect if binary
        let is_binary = Self::is_binary(&mut buf_reader)?;

        // Create appropriate reader
        let reader: Box<dyn DxfStreamReader> = if is_binary {
            Box::new(XDataRecorder::new(Box::new(DxfBinaryReader::new(
                buf_reader,
            )?)))
        } else {
            // Seek back to start for text DXF files
            buf_reader.seek(std::io::SeekFrom::Start(0))?;
            Box::new(XDataRecorder::new(Box::new(DxfTextReader::new(
                buf_reader,
            )?)))
        };

        Ok(Self {
            reader,
            config: DxfReaderConfiguration::default(),
            estimated_entities,
            source_path: None,
        })
    }

    /// Create a new DXF reader from a file path
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self> {
        let source_path = Some(path.as_ref().to_string_lossy().into_owned());
        let file = File::open(path)?;
        let mut buf_reader = BufReader::with_capacity(64 * 1024, file);

        // Estimate entity count from stream size (~300 bytes per entity on average)
        let stream_size = buf_reader.seek(std::io::SeekFrom::End(0)).unwrap_or(0);
        buf_reader.seek(std::io::SeekFrom::Start(0))?;
        let estimated_entities = (stream_size as usize / 300).max(16);

        // Detect if binary
        let is_binary = Self::is_binary(&mut buf_reader)?;

        // Create appropriate reader
        let reader: Box<dyn DxfStreamReader> = if is_binary {
            Box::new(XDataRecorder::new(Box::new(DxfBinaryReader::new(
                buf_reader,
            )?)))
        } else {
            // Seek back to start for text DXF files
            buf_reader.seek(std::io::SeekFrom::Start(0))?;
            Box::new(XDataRecorder::new(Box::new(DxfTextReader::new(
                buf_reader,
            )?)))
        };

        Ok(Self {
            reader,
            config: DxfReaderConfiguration::default(),
            estimated_entities,
            source_path,
        })
    }

    /// Check if a stream contains binary DXF data
    fn is_binary<R: Read + Seek>(reader: &mut R) -> Result<bool> {
        const SENTINEL: &[u8] = b"AutoCAD Binary DXF";
        let mut buffer = vec![0u8; SENTINEL.len()];

        // Try to read the sentinel bytes
        let bytes_read = reader.read(&mut buffer)?;

        // Always seek back to start after checking
        reader.seek(std::io::SeekFrom::Start(0))?;

        // If file is too small or doesn't match, it's not binary
        if bytes_read < SENTINEL.len() {
            return Ok(false);
        }

        Ok(buffer == SENTINEL)
    }

    /// Set the reader configuration.
    pub fn with_configuration(mut self, config: DxfReaderConfiguration) -> Self {
        self.config = config;
        self
    }

    fn read_diagnostic(
        &self,
        code: impl Into<String>,
        stage: ReadStage,
        message: impl Into<String>,
    ) -> ReadDiagnostic {
        let context = self.reader.diagnostic_context();
        let mut diagnostic = ReadDiagnostic::new(code, stage, message);
        diagnostic.source_offset = context.source_offset;
        diagnostic.source_offset_basis = Some("file-byte".to_string());
        diagnostic.source_line = context.source_line;
        diagnostic.record_handle = context.record_handle;
        diagnostic.record_type = context.record_type;
        diagnostic
    }

    /// Read a DXF file and return a CadDocument
    pub fn read(self) -> Result<CadDocument> {
        self.read_with_stats().map(|outcome| outcome.document)
    }

    /// Recover as much usable drawing data as possible and apply conservative
    /// document repairs. Recovery always enables failsafe parsing.
    pub fn recover(mut self) -> Result<crate::io::recover::RecoverOutcome> {
        self.config.failsafe = true;
        crate::io::recover::RecoverOutcome::from_read_outcome(self.read_with_stats()?)
    }

    /// Read a DXF file and return the document with source/decode statistics.
    pub fn read_with_stats(mut self) -> Result<crate::io::read::ReadOutcome> {
        // Set default encoding if provided
        if let Some(ref encoding_name) = self.config.default_encoding {
            if let Some(enc) = crate::io::dxf::code_page::encoding_from_code_page(encoding_name) {
                self.reader.set_encoding(enc);
            }
        }

        // Create document with pre-allocated entity storage
        let mut document = CadDocument::new();
        // Stays empty unless the header gives `$CANNOSCALE`.
        document.header.current_annotation_scale.clear();
        document.entities.reserve(self.estimated_entities);
        document.entity_index.reserve(self.estimated_entities);

        // Snapshot the handles initialize_defaults() handed to its well-known
        // table entries. The file may reuse one of those handles for its own
        // records while lacking the default entry itself; re-handling that
        // case after parsing prevents duplicate handles in written output
        // (issue #51 comment by Apicqq).
        let default_entry_handles = snapshot_default_entry_handles(&document);

        // Read all sections
        let failsafe = self.config.failsafe;
        let mut source_sections = 0usize;
        let mut source_records = 0usize;
        let mut decoded_source_records = 0usize;
        let mut skipped_source_records = 0usize;
        let mut record_stream_read = false;
        let mut stream_completed = false;
        let mut diagnostics = Vec::new();
        let mut file_classes = Vec::new();

        loop {
            let pair = match self.reader.read_pair() {
                Ok(Some(pair)) => pair,
                Ok(None) if failsafe => {
                    let message = "Drawing stream ended before the EOF marker".to_string();
                    document.notifications.notify(
                        crate::notification::NotificationType::Error,
                        message.clone(),
                    );
                    push_read_diagnostic(
                        &mut diagnostics,
                        self.read_diagnostic(
                            "stream-ended-early",
                            ReadStage::RecordStream,
                            message,
                        ),
                    );
                    break;
                }
                Ok(None) => {
                    return Err(DxfError::Parse(
                        "drawing stream ended before the EOF marker".to_string(),
                    ));
                }
                Err(error) if failsafe => {
                    let message = format!("Error reading drawing stream: {}", error);
                    document.notifications.notify(
                        crate::notification::NotificationType::Error,
                        message.clone(),
                    );
                    push_read_diagnostic(
                        &mut diagnostics,
                        self.read_diagnostic(
                            "stream-read-failed",
                            ReadStage::RecordStream,
                            message,
                        ),
                    );
                    break;
                }
                Err(error) => return Err(error),
            };
            if pair.code == 0 && pair.value_string == "SECTION" {
                // Read section name
                let section_pair = match self.reader.read_pair() {
                    Ok(Some(section_pair)) => Some(section_pair),
                    Ok(None) if failsafe => {
                        let message = "Drawing stream ended before the section name".to_string();
                        document.notifications.notify(
                            crate::notification::NotificationType::Error,
                            message.clone(),
                        );
                        push_read_diagnostic(
                            &mut diagnostics,
                            self.read_diagnostic(
                                "section-name-missing",
                                ReadStage::Section,
                                message,
                            ),
                        );
                        break;
                    }
                    Ok(None) => {
                        return Err(DxfError::Parse(
                            "drawing stream ended before the section name".to_string(),
                        ));
                    }
                    Err(error) if failsafe => {
                        let message = format!("Error reading section name: {}", error);
                        document.notifications.notify(
                            crate::notification::NotificationType::Error,
                            message.clone(),
                        );
                        push_read_diagnostic(
                            &mut diagnostics,
                            self.read_diagnostic(
                                "section-name-read-failed",
                                ReadStage::Section,
                                message,
                            ),
                        );
                        break;
                    }
                    Err(error) => return Err(error),
                };
                if let Some(section_pair) = section_pair {
                    if section_pair.code == 2 {
                        let section_name = section_pair.value_string.clone();
                        let carries_records = matches!(
                            section_name.as_str(),
                            "TABLES" | "BLOCKS" | "ENTITIES" | "OBJECTS" | "ACDSDATA"
                        );
                        let decoded_before = decoded_source_records;
                        let result = match section_name.as_str() {
                            "HEADER" => self.read_header_section(&mut document),
                            "CLASSES" => self
                                .read_classes_section(&mut document)
                                .map(|classes| file_classes.extend(classes)),
                            "TABLES" => self.read_tables_section(
                                &mut document,
                                &mut decoded_source_records,
                                &mut skipped_source_records,
                                &mut diagnostics,
                            ),
                            "BLOCKS" => self.read_blocks_section(
                                &mut document,
                                &mut decoded_source_records,
                                &mut skipped_source_records,
                                &mut diagnostics,
                            ),
                            "ENTITIES" => self.read_entities_section(
                                &mut document,
                                &mut decoded_source_records,
                                &mut skipped_source_records,
                                &mut diagnostics,
                            ),
                            "OBJECTS" => self.read_objects_section(
                                &mut document,
                                &mut decoded_source_records,
                                &mut skipped_source_records,
                                &mut diagnostics,
                            ),
                            "ACDSDATA" => self.read_acdsdata_section(&mut document),
                            "THUMBNAILIMAGE" => self.read_thumbnail_section(&mut document),
                            _ => {
                                // Skip unknown section
                                self.skip_section()
                            }
                        };

                        if carries_records {
                            source_sections = source_sections.saturating_add(1);
                            record_stream_read = true;
                            let decoded = decoded_source_records.saturating_sub(decoded_before);
                            source_records = source_records.saturating_add(decoded);
                        }

                        // In failsafe mode, catch errors and continue
                        if let Err(e) = result {
                            if failsafe {
                                let message =
                                    format!("Error reading {} section: {}", section_name, e);
                                document.notifications.notify(
                                    crate::notification::NotificationType::Error,
                                    message.clone(),
                                );
                                let mut diagnostic = self.read_diagnostic(
                                    "section-read-failed",
                                    ReadStage::Section,
                                    message,
                                );
                                diagnostic.section = Some(section_name.clone());
                                push_read_diagnostic(&mut diagnostics, diagnostic);
                                skipped_source_records = skipped_source_records.saturating_add(1);
                                // Try to skip to the end of the section
                                #[expect(clippy::let_underscore_must_use, reason = "a section that cannot be skipped fails the next read, which reports it")]
                                let _: Result<()> = self.skip_section();
                            } else {
                                return Err(e);
                            }
                        }
                    }
                }
            } else if pair.code == 0 && pair.value_string == "EOF" {
                stream_completed = true;
                break;
            }
        }

        // Post-read resolution: advance the allocator past every file-sourced
        // identity before re-handling surviving defaults, then assign owners
        // and repair cross-references.
        document.synchronize_handle_allocator();
        rehandle_colliding_default_entries(&mut document, &default_entry_handles);
        renumber_proxy_classes(&mut document, &file_classes);
        add_referenced_missing_layers(&mut document);
        document.resolve_references();
        resolve_table_xrefs(&mut document);
        // Must follow `resolve_references`: handle-less legacy table records
        // (R12 STYLE entries) only receive their handles there, so running this
        // earlier would resolve every reference to a null handle.
        rewire_stale_text_style_references(&mut document);
        drop_leader_hook_vertices(&mut document);
        rewire_dangling_layout_block_records(&mut document);
        if document.version < crate::types::DxfVersion::AC1032 {
            super::multiline_attributes::merge(&mut document, false);
        }
        document.ensure_model_layout();
        if document.version == crate::types::DxfVersion::AC1009 {
            let layers: HashMap<_, _> = document
                .layers
                .iter()
                .map(|layer| (crate::tables::normalize_name(&layer.name), layer.handle))
                .collect();
            for entity in document.entities_mut_keep_raw() {
                if let EntityType::Viewport(viewport) = entity {
                    crate::io::dwg::legacy_viewport::restore_r12(viewport, |name| {
                        layers.get(&crate::tables::normalize_name(name)).copied()
                    });
                }
            }
        }

        // Pre-R2004 (R2000/R14) down-saved gradient hatches keep their gradient
        // in the ACAD round-trip metadata (GradientColor1/2ACI EED + an
        // ACAD_XREC_ROUNDTRIP XRecord) rather than a native gradient block, so
        // they read back as flat solid fills. Rebuild them — gated to pre-R2004
        // so a native R2004+ gradient (read directly) always wins over any
        // stale round-trip EED left by an earlier edit.
        if document.version < crate::types::DxfVersion::AC1018 {
            crate::io::dwg::dwg_reader::recover_roundtrip_gradients(&mut document);
            // Pre-R2004 also stores an MTEXT background fill as round-trip EED
            // rather than the native codes; rebuild it (dimension text fills).
            crate::io::dwg::dwg_reader::recover_mtext_bg_roundtrip(&mut document);
        }

        // Vertex ids are absent in pre-R2010 sources while constraint edge
        // subentities already reference them; rebuild the ids so the
        // references survive a re-encode to R2010+ formats.
        document.restore_constraint_vertex_ids();
        // An annotative object saved down to an older format is stored as
        // one copy per scale; rebuild it as AutoCAD does on open.
        crate::io::recompose_annotative_objects(&mut document, &[]);
        crate::io::mark_annotative_mtexts(&mut document);
        // Remember group 71 independently of the per-path source counts.
        // A later edit must not turn a newly emptied list into a source fact.
        document.source_hatch_links = document
            .entities()
            .filter_map(|entity| {
                let EntityType::Hatch(hatch) = entity else {
                    return None;
                };
                if hatch.is_mpolygon
                    || !hatch.is_associative
                    || hatch.paths.is_empty()
                    || hatch.paths.iter().any(|p| !p.boundary_handles.is_empty())
                {
                    return None;
                }
                Some((
                    hatch.common.handle,
                    crate::document::SourceHatchLinks {
                        paths: vec![Vec::new(); hatch.paths.len()],
                        missing: Default::default(),
                    },
                ))
            })
            .collect();
        // An R14 hatch is an INSERT of a block with its definition in the
        // INSERT's XDATA; AutoCAD opens it as a HATCH.
        crate::io::convert_r14_hatches(&mut document);

        source_records = source_records.saturating_add(skipped_source_records);
        crate::objects::restore_table_entity_roundtrip(&mut document, &mut diagnostics);
        let stats = crate::io::read::ReadStats::from_document(
            &document,
            SourceFormat::Dxf,
            source_sections,
            source_records,
            decoded_source_records,
            skipped_source_records,
            record_stream_read,
            failsafe,
            stream_completed,
            diagnostics,
        );
        crate::document::sync_dimension_arrow_header(&mut document);
        if document.header.current_annotation_scale.is_empty() {
            document.header.current_annotation_scale = "1:1".to_string();
            crate::io::dwg::dwg_document_builder::DwgDocumentBuilder::reflect_annotation_scale(
                &mut document,
            );
        }
        document.source_path = self.source_path.take();
        crate::objects::restore_visual_style_roundtrip(&mut document);
        crate::objects::restore_table_style_roundtrip(&mut document);
        Ok(crate::io::read::ReadOutcome::new(document, stats))
    }

    /// Read the HEADER section
    fn read_header_section(&mut self, document: &mut CadDocument) -> Result<()> {
        let mut section_reader = SectionReader::new(&mut self.reader);
        section_reader.read_header(document)
    }

    /// Read the CLASSES section; returns the file's class names in order.
    fn read_classes_section(&mut self, document: &mut CadDocument) -> Result<Vec<String>> {
        let mut section_reader = SectionReader::new(&mut self.reader);
        section_reader.read_classes(document)
    }

    /// Read the TABLES section
    fn read_tables_section(
        &mut self,
        document: &mut CadDocument,
        decoded_records: &mut usize,
        skipped_records: &mut usize,
        diagnostics: &mut Vec<ReadDiagnostic>,
    ) -> Result<()> {
        let mut section_reader =
            SectionReader::new(&mut self.reader).with_failsafe(self.config.failsafe);
        let result = section_reader.read_tables(document);
        *decoded_records = decoded_records.saturating_add(section_reader.decoded_records());
        Self::collect_section_recovery(
            &mut section_reader,
            document,
            "TABLES",
            skipped_records,
            diagnostics,
        );
        result
    }

    /// Read the BLOCKS section
    fn read_blocks_section(
        &mut self,
        document: &mut CadDocument,
        decoded_records: &mut usize,
        skipped_records: &mut usize,
        diagnostics: &mut Vec<ReadDiagnostic>,
    ) -> Result<()> {
        let mut section_reader =
            SectionReader::new(&mut self.reader).with_failsafe(self.config.failsafe);
        let result = section_reader.read_blocks(document);
        *decoded_records = decoded_records.saturating_add(section_reader.decoded_records());
        Self::collect_section_recovery(
            &mut section_reader,
            document,
            "BLOCKS",
            skipped_records,
            diagnostics,
        );
        result
    }

    /// Read the ENTITIES section
    fn read_entities_section(
        &mut self,
        document: &mut CadDocument,
        decoded_records: &mut usize,
        skipped_records: &mut usize,
        diagnostics: &mut Vec<ReadDiagnostic>,
    ) -> Result<()> {
        let mut section_reader =
            SectionReader::new(&mut self.reader).with_failsafe(self.config.failsafe);
        let result = section_reader.read_entities(document);
        *decoded_records = decoded_records.saturating_add(section_reader.decoded_records());
        Self::collect_section_recovery(
            &mut section_reader,
            document,
            "ENTITIES",
            skipped_records,
            diagnostics,
        );
        result
    }

    /// Read the OBJECTS section
    fn read_objects_section(
        &mut self,
        document: &mut CadDocument,
        decoded_records: &mut usize,
        skipped_records: &mut usize,
        diagnostics: &mut Vec<ReadDiagnostic>,
    ) -> Result<()> {
        let mut section_reader =
            SectionReader::new(&mut self.reader).with_failsafe(self.config.failsafe);
        let result = section_reader.read_objects(document);
        *decoded_records = decoded_records.saturating_add(section_reader.decoded_records());
        Self::collect_section_recovery(
            &mut section_reader,
            document,
            "OBJECTS",
            skipped_records,
            diagnostics,
        );
        result
    }

    fn collect_section_recovery(
        section_reader: &mut SectionReader<'_>,
        document: &mut CadDocument,
        section: &str,
        skipped_records: &mut usize,
        diagnostics: &mut Vec<ReadDiagnostic>,
    ) {
        *skipped_records = skipped_records.saturating_add(section_reader.skipped_records());
        for mut warning in section_reader.take_leader_diagnostics() {
            warning.section = Some(section.into());
            crate::io::leader_codes::report(&mut document.notifications, diagnostics, warning);
        }
        for recovery in section_reader.take_recovery_errors() {
            let message = format!("Error reading {} record: {}", section, recovery.message);
            document.notifications.notify(
                crate::notification::NotificationType::Error,
                message.clone(),
            );
            let mut diagnostic =
                ReadDiagnostic::new("record-read-failed", ReadStage::RecordStream, message);
            diagnostic.section = Some(section.to_string());
            diagnostic.source_offset = recovery.context.source_offset;
            diagnostic.source_offset_basis = Some("file-byte".to_string());
            diagnostic.source_line = recovery.context.source_line;
            diagnostic.record_handle = recovery.context.record_handle;
            diagnostic.record_type = recovery.context.record_type;
            push_read_diagnostic(diagnostics, diagnostic);
        }
    }

    /// Read the ACDSDATA section (the AcDb data store).
    ///
    /// From R2013 (AC1027) on, a 3D solid / region / body / surface no longer
    /// carries its ACIS geometry inline in the entity (the `AcDbModelerGeometry`
    /// block is empty); the binary SAB blob lives here instead, in an
    /// `ACDSRECORD` whose `ASM_Data` property is bound to the owning entity by a
    /// 320 soft-pointer handle. The DWG reader gets this from the merged AcDs
    /// stream; the DXF reader used to skip the whole section, leaving every
    /// modeler entity geometry-less. Parse the records, then attach each SAB
    /// blob to its entity so the same downstream SAB → mesh path runs.
    fn read_acdsdata_section(&mut self, document: &mut CadDocument) -> Result<()> {
        // (entity handle, SAB bytes) pairs collected from ASM_Data records.
        let mut blobs: Vec<(u64, Vec<u8>)> = Vec::new();

        // Per-record accumulator, flushed on each record/schema boundary (0-code).
        let mut cur_handle: Option<u64> = None;
        let mut is_asm = false;
        let mut chunks: Vec<u8> = Vec::new();

        while let Some(pair) = self.reader.read_pair()? {
            if pair.code == 0 {
                // Record boundary — flush a complete ASM_Data record.
                if is_asm && !chunks.is_empty() {
                    if let Some(h) = cur_handle {
                        blobs.push((h, std::mem::take(&mut chunks)));
                    }
                }
                cur_handle = None;
                is_asm = false;
                chunks.clear();
                if pair.value_string == "ENDSEC" {
                    break;
                }
                continue;
            }
            match pair.code {
                // AcDbDs::ID soft-pointer to the owning entity.
                320 => {
                    if let Ok(h) = u64::from_str_radix(pair.value_string.trim(), 16) {
                        cur_handle = Some(h);
                    }
                }
                // Property name — the binary payload that follows is ACIS only
                // for the ASM_Data property (Thumbnail_Data etc. are skipped).
                2 => is_asm = pair.value_string == "ASM_Data",
                // Binary chunk (hex-encoded); only kept once inside ASM_Data.
                310 if is_asm => {
                    let hex = pair.value_string.trim().as_bytes();
                    let mut i = 0;
                    while i + 1 < hex.len() {
                        let hi = (hex[i] as char).to_digit(16);
                        let lo = (hex[i + 1] as char).to_digit(16);
                        if let (Some(hi), Some(lo)) = (hi, lo) {
                            chunks.push((hi * 16 + lo) as u8);
                        }
                        i += 2;
                    }
                }
                _ => {}
            }
        }

        // Attach each SAB blob to its modeler entity.
        for (handle, sab) in blobs {
            let Some(entity) = document.get_entity_mut(Handle::new(handle)) else {
                continue;
            };
            match entity {
                EntityType::Solid3D(e) => {
                    e.acis_data.sab_data = sab;
                    e.acis_data.is_binary = true;
                    e.acis_data.version = AcisVersion::Version2;
                    e.point_of_reference = e
                        .acis_data
                        .geometry_centre()
                        .or_else(|| e.acis_data.placement_origin())
                        .unwrap_or(e.point_of_reference);
                }
                EntityType::Region(e) => {
                    e.acis_data.sab_data = sab;
                    e.acis_data.is_binary = true;
                    e.acis_data.version = AcisVersion::Version2;
                    e.point_of_reference = e
                        .acis_data
                        .geometry_centre()
                        .or_else(|| e.acis_data.placement_origin())
                        .unwrap_or(e.point_of_reference);
                }
                EntityType::Body(e) => {
                    e.acis_data.sab_data = sab;
                    e.acis_data.is_binary = true;
                    e.acis_data.version = AcisVersion::Version2;
                    e.point_of_reference = e
                        .acis_data
                        .geometry_centre()
                        .or_else(|| e.acis_data.placement_origin())
                        .unwrap_or(e.point_of_reference);
                }
                EntityType::Surface(e) => {
                    e.acis_data.sab_data = sab;
                    e.acis_data.is_binary = true;
                    e.acis_data.version = AcisVersion::Version2;
                }
                _ => {}
            }
        }

        Ok(())
    }

    /// The drawing's preview: group 90 is its byte count, the 310 groups
    /// carry the image (a DIB without its file header, or a PNG).
    fn read_thumbnail_section(&mut self, document: &mut CadDocument) -> Result<()> {
        let mut data = Vec::new();
        while let Some(pair) = self.reader.read_pair()? {
            match pair.code {
                0 if pair.value_string == "ENDSEC" => break,
                310 => section_reader::append_hex_bytes(&mut data, &pair.value_string),
                _ => {}
            }
        }
        if !data.is_empty() {
            let format = if data.starts_with(b"\x89PNG") {
                crate::document::PreviewFormat::Png
            } else {
                crate::document::PreviewFormat::Bmp
            };
            document.preview = Some(crate::document::Preview { format, data });
        }
        Ok(())
    }

    /// Skip the current section
    fn skip_section(&mut self) -> Result<()> {
        while let Some(pair) = self.reader.read_pair()? {
            if pair.code == 0 && pair.value_string == "ENDSEC" {
                break;
            }
        }
        Ok(())
    }
}

/// DXF stores a dependency flag and a qualified name, but no block pointer.
/// Look up the host's alias after reading BLOCKS and repairing handles.
fn resolve_table_xrefs(document: &mut CadDocument) {
    let blocks = &document.block_records;
    let resolve = |name: &str| {
        // For a nested reference the complete prefix must name a block.
        let Some((prefix, suffix)) = name.rsplit_once('|') else {
            return Handle::NULL;
        };
        if prefix.is_empty() || suffix.is_empty() {
            return Handle::NULL;
        }
        blocks
            .get(prefix)
            .filter(|b| b.flags.is_xref || b.flags.is_xref_overlay)
            .map_or(Handle::NULL, |b| b.handle)
    };

    for layer in document
        .layers
        .iter_mut()
        .filter(|l| l.flags.xref_dependent)
    {
        layer.xref_block_record_handle = resolve(&layer.name);
    }
    for line in document.line_types.iter_mut().filter(|l| l.xref_dependent) {
        line.xref_block_record_handle = resolve(&line.name);
    }
    for style in document.text_styles.iter_mut().filter(|s| s.xref_dependent) {
        style.xref_block_record_handle = resolve(&style.name);
    }
    for app in document.app_ids.iter_mut().filter(|app| app.xref_dependent) {
        app.xref_block_record_handle = resolve(&app.name);
    }
}

/// Snapshot the handles `initialize_defaults()` handed to its well-known
/// table entries: (table, entry name) → handle.
fn snapshot_default_entry_handles(document: &CadDocument) -> HashMap<(&'static str, String), u64> {
    let mut map: HashMap<(&'static str, String), u64> = HashMap::new();
    macro_rules! snapshot {
        ($tag:literal, $table:expr) => {
            for entry in $table.iter() {
                let handle = entry.handle().value();
                if handle != 0 {
                    map.insert(($tag, entry.name().to_string()), handle);
                }
            }
        };
    }
    snapshot!("layers", document.layers);
    snapshot!("line_types", document.line_types);
    snapshot!("text_styles", document.text_styles);
    snapshot!("dim_styles", document.dim_styles);
    snapshot!("app_ids", document.app_ids);
    snapshot!("views", document.views);
    snapshot!("vports", document.vports);
    snapshot!("ucss", document.ucss);
    snapshot!("vx_table", document.vx_table);
    snapshot!("block_records", document.block_records);
    map
}

/// Turns the class numbers of proxies read from DXF into numbers of the
/// document's class table.
///
/// A DXF proxy entity or object names its class by `500 + index` of the
/// class in the file's CLASSES section (`file_classes`). The reader merges
/// the file's classes into the default table by name, so a file class sits
/// at another place in the document: its number there is found by name. A
/// number naming no class of the file becomes 0 (no class); numbers below
/// 500 name no class and are kept.
fn renumber_proxy_classes(document: &mut CadDocument, file_classes: &[String]) {
    let numbers: Vec<i32> = file_classes
        .iter()
        .map(|name| {
            document
                .classes
                .get_by_name(name)
                .filter(|_| !name.is_empty())
                .map_or(0, |class| i32::from(class.class_number))
        })
        .collect();
    let document_number = |class_id: &mut i32| {
        if *class_id >= 500 {
            *class_id = usize::try_from(*class_id - 500)
                .ok()
                .and_then(|index| numbers.get(index))
                .copied()
                .unwrap_or(0);
        }
    };
    for entity in document.entities_mut_keep_raw() {
        if let EntityType::Extended(extended) = entity {
            if let crate::entities::ExtendedEntityData::Proxy(proxy) = &mut extended.data {
                document_number(&mut proxy.class_id);
            }
        }
    }
    #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
    for object in document.objects.values_mut() {
        if let crate::objects::ObjectType::ProxyObject(proxy) = object {
            document_number(&mut proxy.class_id);
        }
    }
}

/// Re-handle surviving `initialize_defaults()` entries whose handles the
/// file reused for its own records.
///
/// `CadDocument::new()` creates well-known entries (Standard text style and
/// dimstyle, ByLayer/ByBlock linetypes, ...) before the file is parsed. When
/// the file lacks such an entry but uses its handle for one of its own
/// records, the writer would emit two records with the same handle — a hard
/// integrity error CAD applications reject. Nothing inside the file
/// references a default the file does not contain, so the surviving default
/// is moved to a fresh handle and header references still pointing at it
/// follow (issue #51 comment by Apicqq).
fn rehandle_colliding_default_entries(
    document: &mut CadDocument,
    defaults: &HashMap<(&'static str, String), u64>,
) {
    if defaults.is_empty() {
        return;
    }

    // Count how often every handle occurs across everything that is
    // written: table entries, block-record placeholder handles, entities
    // and objects.
    let mut usage: HashMap<u64, usize> = HashMap::new();
    macro_rules! count {
        ($handle:expr) => {{
            let handle: u64 = $handle;
            if handle != 0 {
                *usage.entry(handle).or_insert(0) += 1;
            }
        }};
    }
    macro_rules! count_table {
        ($table:expr) => {
            for entry in $table.iter() {
                count!(entry.handle().value());
            }
        };
    }
    count_table!(document.layers);
    count_table!(document.line_types);
    count_table!(document.text_styles);
    count_table!(document.dim_styles);
    count_table!(document.app_ids);
    count_table!(document.views);
    count_table!(document.vports);
    count_table!(document.ucss);
    count_table!(document.vx_table);
    count_table!(document.block_records);
    for br in document.block_records.iter() {
        count!(br.block_entity_handle.value());
        count!(br.block_end_handle.value());
    }
    for entity in document.entities() {
        count!(entity.common().handle.value());
    }
    #[expect(clippy::iter_over_hash_type, reason = "counts each handle")]
    for handle in document.objects.keys() {
        count!(handle.value());
    }

    let collides = |tag: &'static str, name: &str, handle: u64| -> bool {
        handle != 0
            && defaults.get(&(tag, name.to_string())) == Some(&handle)
            && usage.get(&handle).copied().unwrap_or(0) > 1
    };

    // Collect (tag, name, old handle) candidates first, then apply, in a
    // deterministic table order.
    let mut moves: Vec<(&'static str, String, u64)> = Vec::new();
    macro_rules! collect {
        ($tag:literal, $table:expr) => {
            for entry in $table.iter() {
                if collides($tag, entry.name(), entry.handle().value()) {
                    moves.push(($tag, entry.name().to_string(), entry.handle().value()));
                }
            }
        };
    }
    collect!("layers", document.layers);
    collect!("line_types", document.line_types);
    collect!("text_styles", document.text_styles);
    collect!("dim_styles", document.dim_styles);
    collect!("app_ids", document.app_ids);
    collect!("views", document.views);
    collect!("vports", document.vports);
    collect!("ucss", document.ucss);
    collect!("vx_table", document.vx_table);
    collect!("block_records", document.block_records);

    for (tag, name, old) in moves {
        let new = document.allocate_handle();
        macro_rules! apply {
            ($t:literal, $table:expr) => {
                if tag == $t {
                    if let Some(entry) = $table.get_mut(&name) {
                        entry.set_handle(new);
                    }
                }
            };
        }
        apply!("layers", document.layers);
        apply!("line_types", document.line_types);
        apply!("text_styles", document.text_styles);
        apply!("dim_styles", document.dim_styles);
        apply!("app_ids", document.app_ids);
        apply!("views", document.views);
        apply!("vports", document.vports);
        apply!("ucss", document.ucss);
        apply!("vx_table", document.vx_table);
        apply!("block_records", document.block_records);

        // Header references that still point at the moved default follow,
        // but only those selecting an entry of the moved one's table: a
        // default APPID sharing the file's `*Model_Space` handle must not
        // drag the model-space header reference along (#64).
        let header = &mut document.header;
        macro_rules! follow {
            ($field:ident, $t:literal) => {
                if tag == $t && header.$field.value() == old {
                    header.$field = new;
                }
            };
        }
        follow!(current_layer_handle, "layers");
        follow!(continuous_linetype_handle, "line_types");
        follow!(bylayer_linetype_handle, "line_types");
        follow!(current_linetype_handle, "line_types");
        follow!(byblock_linetype_handle, "line_types");
        follow!(current_text_style_handle, "text_styles");
        follow!(dim_text_style_handle, "text_styles");
        follow!(current_dimstyle_handle, "dim_styles");
        follow!(model_space_block_handle, "block_records");
        follow!(paper_space_block_handle, "block_records");
        follow!(dim_linetype_handle, "line_types");
        follow!(dim_linetype1_handle, "line_types");
        follow!(dim_linetype2_handle, "line_types");

        // Default entries cross-referencing the moved one (the Standard
        // dimstyle points at the Standard text style).
        if tag == "text_styles" {
            for ds in document.dim_styles.iter_mut() {
                if ds.dimtxsty_handle.value() == old {
                    ds.dimtxsty_handle = new;
                }
            }
        }
    }
}

fn rewire_dangling_layout_block_records(document: &mut CadDocument) {
    use crate::objects::ObjectType;

    let records: HashMap<u64, String> = document
        .block_records
        .iter()
        .map(|record| (record.handle.value(), record.name.to_ascii_lowercase()))
        .collect();
    let mut dangling = Vec::new();
    let mut owned = std::collections::HashSet::new();
    #[expect(clippy::iter_over_hash_type, reason = "the dangling layouts are sorted below")]
    for (handle, object) in &document.objects {
        if let ObjectType::Layout(layout) = object {
            if records.contains_key(&layout.block_record.value()) {
                owned.insert(layout.block_record.value());
            } else {
                dangling.push((
                    layout.tab_order,
                    *handle,
                    layout.name.eq_ignore_ascii_case("Model"),
                ));
            }
        }
    }
    if dangling.is_empty() {
        return;
    }
    dangling.sort();

    // `*Paper_Space` first, then `*Paper_Space0`, `*Paper_Space1`, ...
    let mut free_paper: Vec<(Option<u64>, u64)> = records
        .iter()
        .filter(|(handle, _)| !owned.contains(*handle))
        .filter_map(|(handle, name)| {
            let suffix = name.strip_prefix("*paper_space")?;
            let order = if suffix.is_empty() {
                None
            } else {
                Some(suffix.parse().ok()?)
            };
            Some((order, *handle))
        })
        .collect();
    free_paper.sort();
    let mut free_paper = free_paper.into_iter().map(|(_, handle)| handle);
    let model = document.header.model_space_block_handle.value();

    for (_, layout_handle, is_model) in dangling {
        let target = if is_model && records.contains_key(&model) && !owned.contains(&model) {
            model
        } else if is_model {
            continue;
        } else {
            let Some(handle) = free_paper.next() else {
                continue;
            };
            handle
        };
        owned.insert(target);
        if let Some(ObjectType::Layout(layout)) = document.objects.get_mut(&layout_handle) {
            layout.block_record = Handle::new(target);
        }
        if let Some(record) = document
            .block_records
            .iter_mut()
            .find(|record| record.handle.value() == target)
        {
            record.layout = layout_handle;
        }
    }
}

/// A DXF may put entities on layers its LAYER table does not list; AutoCAD
/// creates those layers on import. Add each as a default layer so the name
/// survives a DWG save, where layers are referenced by handle (issue #763).
fn add_referenced_missing_layers(document: &mut CadDocument) {
    let mut missing: Vec<String> = Vec::new();
    for entity in document.entities.iter() {
        let name = entity.common().layer.trim();
        if !name.is_empty()
            && !document.layers.contains(name)
            && !missing.iter().any(|m| m.eq_ignore_ascii_case(name))
        {
            missing.push(name.to_string());
        }
    }
    for name in missing {
        document.layers.add_missing(crate::tables::Layer::new(name));
    }
}

/// Takes the point a hook line starts at out of the vertices of the hooked
/// leaders of a DXF drawing.
///
/// AutoCAD writes a LEADER with a hook (group 75 is 1) with that point as
/// one more vertex before the last. DWG has no such vertex and the model
/// follows DWG ([`Leader::vertices`](crate::entities::Leader)). The vertex
/// before the last is taken for that point when the last two vertices lie
/// along the horizontal direction and are one arrow apart: DIMASZ times
/// DIMSCALE of the leader's dimension style with its `DSTYLE` overrides,
/// which is how long AutoCAD draws a hook. A file of another writer that
/// sets the flag and lists the leader's own vertices only keeps them, unless
/// its last segment happens to be exactly that long and that way.
///
/// Runs after the whole file is read: the styles need not come before the
/// entities.
fn drop_leader_hook_vertices(document: &mut CadDocument) {
    use crate::entities::leader::LeaderPathType;
    let mut hooked: Vec<(Handle, f64)> = Vec::new();
    for entity in document.entities() {
        let EntityType::Leader(leader) = entity else {
            continue;
        };
        if !leader.hookline_enabled
            || leader.path_type != LeaderPathType::StraightLine
            || leader.vertices.len() < 3
        {
            continue;
        }
        let Some(style) = document.dim_styles.get(&leader.dimension_style) else {
            continue;
        };
        let overridden = style.with_overrides(&leader.common.extended_data);
        let style = overridden.as_ref().unwrap_or(style);
        // DIMSCALE 0 scales by the layout: no factor is known here.
        let scale = if style.dimscale.is_finite() && style.dimscale != 0.0 {
            style.dimscale.abs()
        } else {
            1.0
        };
        hooked.push((leader.common.handle, (style.dimasz * scale).abs()));
    }
    if hooked.is_empty() {
        return;
    }
    let sizes: HashMap<Handle, f64> = hooked.into_iter().collect();
    for entity in document.entities_mut_keep_raw() {
        let EntityType::Leader(leader) = entity else {
            continue;
        };
        let Some(&arrow) = sizes.get(&leader.common.handle) else {
            continue;
        };
        let count = leader.vertices.len();
        if count < 3 || !(arrow.is_finite() && arrow > 1e-12) {
            continue;
        }
        let hook = leader.vertices[count - 1] - leader.vertices[count - 2];
        let along = leader.horizontal_direction;
        let (length, axis) = (hook.length(), along.length());
        // What a coordinate loses as text, and no more.
        let one_arrow = (length - arrow).abs() <= 1e-6 * arrow;
        if one_arrow && axis > 1e-12 && hook.cross(&along).length() <= 1e-6 * length * axis {
            leader.vertices.remove(count - 2);
        }
    }
}

/// Re-point text-style handles on default records that no longer resolve to a
/// text style.
///
/// The default Standard DIMSTYLE and Standard MLEADERSTYLE both wire their
/// text-style reference to the default Standard TEXT STYLE handle. When the
/// input file replaces that text style with its own record at a different
/// handle, the surviving default is left pointing at a numeric handle the file
/// has since given to an unrelated record - e.g. the ByBlock linetype - and the
/// writer emits a `340`/`342` that consumers resolve to the wrong table
/// (issues #64 and #68). Re-point such stale handles at the file's text style
/// of the same name. The DWG reader seeds the same defaults and runs this too.
pub(crate) fn rewire_stale_text_style_references(document: &mut CadDocument) {
    let text_style_handles: std::collections::HashSet<u64> = document
        .text_styles
        .iter()
        .map(|style| style.handle.value())
        .collect();
    let is_stale =
        |handle: Handle| !handle.is_null() && !text_style_handles.contains(&handle.value());

    // The default wiring is Standard -> Standard, so a stale reference is
    // re-pointed at the text style carrying the same name as the record that
    // holds it. When no such text style exists the handle is left alone rather
    // than guessed at.
    let resolve = |document: &CadDocument, name: &str| -> Option<Handle> {
        document.text_styles.get(name).map(|s| s.handle)
    };

    // ── DIMSTYLE (group 340) ──
    let mut stale_names: Vec<String> = Vec::new();
    for style in document.dim_styles.iter() {
        if is_stale(style.dimtxsty_handle) {
            stale_names.push(style.name().to_string());
        }
    }
    for name in stale_names {
        if let Some(new) = resolve(document, &name) {
            if let Some(style) = document.dim_styles.get_mut(&name) {
                style.dimtxsty_handle = new;
            }
        }
    }

    // ── MLEADERSTYLE (group 342) ──
    let mut stale_styles: Vec<(Handle, String)> = Vec::new();
    #[expect(clippy::iter_over_hash_type, reason = "each style is updated on its own")]
    for (handle, object) in document.objects.iter() {
        if let crate::objects::ObjectType::MultiLeaderStyle(style) = object {
            if style.text_style_handle.is_some_and(is_stale) {
                stale_styles.push((*handle, style.name.clone()));
            }
        }
    }
    for (handle, name) in stale_styles {
        let Some(new) = resolve(document, &name) else {
            continue;
        };
        if let Some(crate::objects::ObjectType::MultiLeaderStyle(style)) =
            document.objects.get_mut(&handle)
        {
            style.text_style_handle = Some(new);
        }
    }
}
