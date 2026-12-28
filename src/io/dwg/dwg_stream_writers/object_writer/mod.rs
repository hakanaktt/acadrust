//! DWG Object / Entity Writer (Sprint 4)
//!
//! Writes all DWG object records — table controls, table entries,
//! block headers, entities in each block, and non-graphical objects
//! (dictionaries, layouts, etc.).
//!
//! Ported from the reference `DwgObjectWriter` (partial class across
//! `DwgObjectWriter.cs`, `…Common.cs`, `…Entities.cs`, `…Objects.cs`).
//!
//! ## Record format
//!
//! Each object record in the output stream is:
//! ```text
//! [ModularShort(len)] [merged-stream bytes] [CRC16]
//! ```
//! The merged-stream bytes contain main + text + handle sub-streams
//! interleaved per the DWG spec.

pub mod associative;
pub mod class_object;
pub mod common;
pub mod data_objects;
pub mod dynamic_block;
pub mod entities;
mod entity_chain;
pub mod field;
pub(crate) mod native_aec;
pub mod objects;

use crate::io::dwg::dwg_reference_type::HandleRefForm;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::document::CadDocument;
use crate::entities::{EntityCommon, EntityType};
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dwg::dwg_version::DwgVersion;
use crate::objects::{ClassObject, ClassObjectData, ObjectType};
use crate::tables::{BlockRecord, TableEntry};
use crate::types::{BoundingBox3D, DxfVersion, Handle};

// ── Helpers ─────────────────────────────────────────────────────────

pub(crate) fn paper_space_block_handle(document: &CadDocument) -> Handle {
    document
        .block_records
        .iter()
        .find(|record| {
            record.handle == document.header.paper_space_block_handle && record.is_paper_space()
        })
        .or_else(|| document.block_records.get("*Paper_Space"))
        .or_else(|| {
            document
                .block_records
                .iter()
                .find(|record| record.is_paper_space())
        })
        .map_or(Handle::NULL, |record| record.handle)
}

/// Reserve the bare paper-space name for the active record without colliding
/// with other layouts. An anonymous name is stored bare (`*U`), as AutoCAD
/// stores it in the BLOCK_HEADER; the BLOCK marker keeps the number.
#[expect(
    clippy::string_slice,
    reason = "the cuts follow the leading `*` and ASCII letters"
)]
fn dwg_block_name<'a>(
    document: &'a CadDocument,
    record: &'a BlockRecord,
    active: Handle,
) -> &'a str {
    if record.is_paper_space() {
        if record.handle == active {
            return "*Paper_Space";
        }
        if record.name.eq_ignore_ascii_case("*Paper_Space") {
            if let Some(active_record) = document.block_records.iter().find(|r| r.handle == active)
            {
                return &active_record.name;
            }
        }
    }
    if record.flags.anonymous && record.name.starts_with('*') {
        let prefix_end = record.name[1..]
            .find(|c: char| !c.is_ascii_alphabetic())
            .map_or(record.name.len(), |pos| pos + 1);
        if record.name[prefix_end..]
            .chars()
            .all(|c| c.is_ascii_digit())
        {
            return &record.name[..prefix_end];
        }
    }
    &record.name
}

/// The block records BLOCK_CONTROL lists, in its order: all but the model
/// space and the active paper space, which it names apart.
fn control_order(document: &CadDocument, active: Handle) -> impl Iterator<Item = &BlockRecord> {
    document
        .block_records
        .iter()
        .filter(move |record| !record.name.eq_ignore_ascii_case("*Model_Space") && record.handle != active)
}

// ── Public struct ───────────────────────────────────────────────────


/// What a re-encoded record's own header stored beyond the entity model:
/// the form of each header reference, with the handle it named, and the
/// colour index its true colour kept. A reference to a handle still listed
/// is written in that form, a colour that is still that true colour keeps
/// its index; anything else takes the crate's choice.
#[derive(Debug, Clone, Default)]
pub(crate) struct StoredHeader {
    pub(crate) handles: Vec<(u64, HandleRefForm)>,
    pub(crate) true_color_index: Option<(crate::types::Color, u16)>,
}

impl StoredHeader {
    /// The stored form of the first listed reference to `handle`, taken
    /// off the list.
    fn take_form(&mut self, handle: u64) -> Option<HandleRefForm> {
        let index = self.handles.iter().position(|(named, _)| *named == handle)?;
        Some(self.handles.remove(index).1)
    }
}

/// Writes all DWG object records (entities + table entries + objects)
/// into a contiguous byte stream, tracking handle→offset pairs for
/// the handle section.
pub struct DwgObjectWriter<'a> {
    /// Target DWG version (controls which fields are emitted)
    pub(super) version: DwgVersion,
    /// DXF version (for R2013/R2018 flag checks)
    pub(super) dxf_version: DxfVersion,
    /// Active paper-space record shared by names, controls and implicit owners.
    pub(super) paper_space_block_handle: Handle,
    /// Reference to the CAD document being written
    pub(super) document: &'a CadDocument,
    /// Per-object scratch writer (main + text + handle streams)
    pub(super) writer: DwgMergedWriter,
    /// Accumulated output bytes (all object records)
    pub(super) output: Vec<u8>,
    /// Handle → byte-offset map (for handle section)
    pub(super) handle_map: Vec<(u64, u32)>,
    /// Queue of non-graphical objects still to be written
    pub(super) object_queue: VecDeque<Handle>,
    /// Previous entity handle for pre-R2004 entity chain
    pub(super) prev_handle: Option<Handle>,
    /// Next entity handle for pre-R2004 entity chain
    pub(super) next_handle: Option<Handle>,
    /// Next handle value for allocating sub-entity handles (vertices, seqend)
    pub(super) next_alloc_handle: u64,
    /// Computed model space extents for VPort view adjustment and header EXTMIN/EXTMAX
    pub(crate) model_space_extents: Option<BoundingBox3D>,
    /// SAB data entries collected during entity writing (AC1027+).
    /// Each entry is (entity_handle, sab_binary_data).
    pub(super) sab_entries: Vec<(Handle, Vec<u8>)>,
    /// Set by a modeler-entity writer immediately before it emits the common
    /// entity data, so the R2013+ `has_ds_data` bit is written `true` for a
    /// 3DSOLID/REGION/BODY/SURFACE that contributes a SAB blob to the AcDs
    /// section. `write_common_entity_data` consumes and clears it, so every
    /// other entity writes `false`.
    pub(super) pending_has_ds_data: bool,
    /// What a re-encoded record's own header stored beyond the entity
    /// model (see [`StoredHeader`]). `write_common_entity_data` consumes
    /// and clears it.
    pub(super) pending_stored_header: Option<StoredHeader>,
    /// Tracks which object handles have already been written to prevent duplicates.
    pub(super) visited_objects: HashSet<Handle>,
    /// Number of emitted records for every class-based type code.
    pub(super) class_instance_counts: HashMap<i16, i32>,
    /// Type code belonging to the record currently being assembled.
    pub(super) pending_type_code: Option<i16>,
    /// False when an opaque record prevents an exact class census.
    pub(super) class_counts_complete: bool,
    /// Every handle actually emitted to the object map. Central guard against
    /// writing the same handle twice (e.g. an xdictionary XRECORD reachable
    /// from more than one path): a duplicate handle is a hard DWG integrity
    /// error that strict audits reject, so register_* skips repeats.
    pub(super) registered_handles: HashSet<u64>,
    /// Each block record's place in BLOCK_CONTROL, which numbers the
    /// anonymous ones.
    pub(super) block_ordinals: std::sync::Arc<HashMap<Handle, usize>>,
    /// Records selected for serialization by the raw-all exclusion filter.
    /// Shared with parallel entity writers so their passthrough decisions agree.
    pub(super) raw_excluded_handles: std::sync::Arc<HashSet<u64>>,
    /// Owner handle overrides for extension dictionaries whose parent entity
    /// was re-allocated (e.g. ATTRIB children of INSERT).
    pub(super) owner_overrides: HashMap<Handle, Handle>,
    /// Pre-allocated handles for table entries that have Handle::NULL in the
    /// document (e.g. user-created linetypes). Keyed by linetype name (uppercase).
    /// Populated before writing any table controls so controls and records agree.
    #[expect(dead_code, reason = "never filled nor read: the pre-allocation it describes is not written yet")]
    pub(super) linetype_handles: HashMap<String, Handle>,
    /// Layer handle written for each entity layer name, as spelled on the
    /// entity; filled by `entity_layer_handle` on first use.
    pub(super) entity_layer_handles: foldhash::HashMap<String, Handle>,
    /// Cached fallback for owners without a direct extension-dictionary handle.
    pub(super) xdic_owner_index: std::sync::Arc<HashMap<Handle, Handle>>,
    pub(super) block_users: std::sync::Arc<HashMap<Handle, Vec<Handle>>>,
    /// Entity mode by owner block record handle (see `get_entity_mode`), built once: looking
    /// the owner up among the block records for every entity made writing a drawing with many
    /// blocks quadratic.
    pub(super) entity_modes: std::sync::Arc<HashMap<Handle, u8>>,
    /// Every handle that will exist in the written file (entities incl. their
    /// attributes, objects, table records, tables). Reactors pointing anywhere
    /// else are dropped on write — a deleted DIMENSION otherwise stays listed in
    /// its DIMSTYLE's reactors (and a deleted VIEWPORT in its layout's), and
    /// readers report "Object handle not found" / "Object was erased".
    pub(super) live_handles: std::sync::Arc<HashSet<u64>>,
}

/// Each written object's handle and the byte offset of its record.
type HandleOffsets = Vec<(u64, u32)>;

/// The SAB data of the ACIS entities written: (entity handle, SAB bytes).
type SabEntries = Vec<(Handle, Vec<u8>)>;

struct ParallelEntityBatch {
    output: Vec<u8>,
    handle_map: Vec<(u64, u32)>,
    object_queue: VecDeque<Handle>,
    registered_handles: HashSet<u64>,
    class_instance_counts: HashMap<i16, i32>,
    class_counts_complete: bool,
}

impl<'a> DwgObjectWriter<'a> {
    // ── Constructor ─────────────────────────────────────────────────

    /// Create a new object writer for the given document and version.
    pub fn new(document: &'a CadDocument) -> crate::error::Result<Self> {
        let version = DwgVersion::from_dxf_version(document.version)?;
        let dxf_version = document.version;
        let encoding = crate::io::dxf::code_page::encoding_from_dwg_code_page(
            crate::io::dxf::code_page::dwg_code_page_index(&document.header.code_page),
        );
        let writer = DwgMergedWriter::with_encoding(version, dxf_version, encoding);

        // Compute safe starting handle for allocation.
        // document.header.handle_seed may be stale (e.g. DWG roundtrip
        // without resolve_references), so scan all handles and use whichever
        // value is higher.
        let mut max_h = document.header.handle_seed.max(document.next_handle());
        for entity in document.entities() {
            match entity {
                EntityType::PolygonMesh(mesh) => {
                    for child in mesh.child_handles() {
                        max_h = max_h.max(child.value().saturating_add(1));
                    }
                }
                EntityType::PolyfaceMesh(mesh) => {
                    if let Some(end) = mesh.seqend_handle {
                        max_h = max_h.max(end.value().saturating_add(1));
                    }
                }
                _ => {}
            }
            let h = entity.common().handle.value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        for (handle, object) in crate::document::in_key_order(&document.objects) {
            if let ObjectType::ClassObject(ClassObject {
                data: ClassObjectData::DataTable(table),
                ..
            }) = object
            {
                table.validate()?;
            }
            let h = handle.value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        for br in document.block_records.iter() {
            let h = br.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
            // Also scan block entity and endblk entity handles:
            // these are written verbatim by write_block_begin/write_block_end
            // but are NOT part of document.entities(), so they would otherwise
            // be missed and cause alloc_handle() to re-issue their handle values.
            let h2 = br.block_entity_handle.value() + 1;
            if h2 > max_h {
                max_h = h2;
            }
            let h3 = br.block_end_handle.value() + 1;
            if h3 > max_h {
                max_h = h3;
            }
        }
        for ly in document.layers.iter() {
            let h = ly.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        for lt in document.line_types.iter() {
            let h = lt.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        for ts in document.text_styles.iter() {
            let h = ts.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        // Also scan the remaining table entries that were previously missed:
        // app_ids, dim_styles, views, vports, ucss
        for a in document.app_ids.iter() {
            let h = a.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        for ds in document.dim_styles.iter() {
            let h = ds.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        for v in document.views.iter() {
            let h = v.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        for vp in document.vports.iter() {
            let h = vp.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
        }
        for u in document.ucss.iter() {
            let h = u.handle().value() + 1;
            if h > max_h {
                max_h = h;
            }
        }

        Ok(Self {
            version,
            dxf_version,
            paper_space_block_handle: paper_space_block_handle(document),
            document,
            writer,
            output: Vec::with_capacity(64 * 1024),
            handle_map: Vec::with_capacity(1024),
            object_queue: VecDeque::new(),
            registered_handles: HashSet::new(),
            raw_excluded_handles: std::sync::Arc::new(HashSet::new()),
            prev_handle: None,
            next_handle: None,
            next_alloc_handle: max_h,
            model_space_extents: None,
            sab_entries: Vec::new(),
            pending_has_ds_data: false,
            pending_stored_header: None,
            visited_objects: HashSet::new(),
            class_instance_counts: HashMap::new(),
            pending_type_code: None,
            class_counts_complete: true,
            owner_overrides: HashMap::new(),
            linetype_handles: HashMap::new(),
            entity_layer_handles: foldhash::HashMap::default(),
            xdic_owner_index: std::sync::Arc::new(Self::build_xdic_owner_index(document)),
            block_users: std::sync::Arc::new(Self::build_block_users(document)),
            entity_modes: std::sync::Arc::new(Self::build_entity_modes(
                document,
                paper_space_block_handle(document),
            )),
            live_handles: std::sync::Arc::new(Self::build_live_handles(document)),
            block_ordinals: std::sync::Arc::new(
                control_order(document, paper_space_block_handle(document))
                    .enumerate()
                    .map(|(ordinal, record)| (record.handle, ordinal))
                    .collect(),
            ),
        })
    }

    fn build_block_users(document: &CadDocument) -> HashMap<Handle, Vec<Handle>> {
        let mut users: HashMap<Handle, Vec<Handle>> =
            HashMap::new();
        for entity in document.entities() {
            let record = match entity {
                EntityType::Insert(insert) => document
                    .block_records
                    .get(&insert.block_name)
                    .map(|r| r.handle),
                EntityType::Table(table) => table.block_record_handle.or_else(|| {
                    document
                        .block_records
                        .get(&table.block_name)
                        .map(|r| r.handle)
                }),
                _ => None,
            };
            if let Some(record) = record.filter(|h| !h.is_null()) {
                users
                    .entry(record)
                    .or_default()
                    .push(entity.common().handle);
            }
        }
        #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
        for list in users.values_mut() {
            list.sort();
        }
        users
    }

    fn block_insert_handles(&self, record: &BlockRecord) -> Vec<Handle> {
        // The insert list holds INSERT entities, and also block records when
        // one xref is nested in another. Keeping only entities dropped the
        // nested xref references, and AutoCAD then purges those xrefs.
        let mut out: Vec<Handle> = record
            .insert_handles
            .iter()
            .copied()
            .filter(|h| self.live_handles.contains(&h.value()))
            .collect();
        // The stored entries stay as they are (a repeat included); an insert
        // found in the drawing is added once. A set beside the list keeps the
        // check linear: a search of the list made the inserts of one block
        // quadratic to write (#1781).
        let mut listed: HashSet<Handle> = out.iter().copied().collect();
        for h in self.block_users.get(&record.handle).into_iter().flatten() {
            if listed.insert(*h) {
                out.push(*h);
            }
        }
        out
    }

    /// Index the fallback ownership lookup used by `extension_dictionary_handle`.
    fn build_live_handles(document: &CadDocument) -> HashSet<u64> {
        let mut s: HashSet<u64> = HashSet::new();
        for e in document.entities() {
            s.insert(e.common().handle.value());
            if let EntityType::Insert(i) = e {
                for a in &i.attributes { s.insert(a.common.handle.value()); }
                if let Some(h) = i.seqend_handle { s.insert(h.value()); }
            }
            if let EntityType::Polyline3D(p) = e {
                s.extend(p.vertices.iter().map(|v| v.handle.value()));
                if let Some(h) = p.seqend_handle { s.insert(h.value()); }
            }
            if let EntityType::PolygonMesh(mesh) = e {
                s.extend(mesh.child_handles().map(|h| h.value()));
            }
            if let EntityType::PolyfaceMesh(mesh) = e {
                s.extend(mesh.seqend_handle.filter(|h| !h.is_null()).map(|h| h.value()));
            }
            if let EntityType::Polyline2D(p) = e {
                s.extend(p.vertices.iter().map(|v| v.handle.value()));
                if let Some(h) = p.seqend_handle { s.insert(h.value()); }
            }
        }
        #[expect(clippy::iter_over_hash_type, reason = "fills a set")]
        for (h, object) in &document.objects {
            if !document.is_unwritten_object(object) {
                s.insert(h.value());
            }
        }
        macro_rules! tbl { ($t:expr) => { s.insert($t.handle().value()); for x in $t.iter() { s.insert(x.handle().value()); } } }
        tbl!(document.layers); tbl!(document.line_types); tbl!(document.text_styles); tbl!(document.block_records);
        tbl!(document.dim_styles); tbl!(document.app_ids); tbl!(document.views); tbl!(document.vports); tbl!(document.ucss);
        for b in document.block_records.iter() { s.insert(b.block_entity_handle.value()); s.insert(b.block_end_handle.value()); }
        s
    }

    /// Reactors that still point at something in this document.
    pub(super) fn live_reactors(&self, reactors: &[Handle]) -> Vec<Handle> {
        reactors.iter().copied().filter(|r| self.live_handles.contains(&r.value())).collect()
    }

    /// owner → child dictionary (see `xdic_owner_index`). Mirrors the fallback in
    /// `CadDocument::extension_dictionary_handle`: only dictionaries with a non-null
    /// handle count, and a dictionary owned by another dictionary is *not* treated as
    /// that dictionary's extension dictionary (ordinary child dictionaries live there).
    fn build_xdic_owner_index(document: &CadDocument) -> HashMap<Handle, Handle> {
        let mut index = HashMap::new();
        // Several dictionaries can share one non-dictionary owner, and
        // `or_insert` keeps the first one seen. `objects` is a hash map, so
        // "first" would be a different dictionary on every write and the
        // extension-dictionary handle that lands in the file would change with
        // it. Walk in handle order so the lowest handle always wins.
        let mut handles: Vec<Handle> = document.objects.keys().copied().collect();
        handles.sort_by_key(|handle| handle.value());
        for handle in handles {
            if let Some(ObjectType::Dictionary(dictionary)) =
                document.objects.get(&handle)
            {
                if handle.is_null() || dictionary.owner.is_null() {
                    continue;
                }
                if matches!(
                    document.objects.get(&dictionary.owner),
                    Some(ObjectType::Dictionary(_))
                ) {
                    continue;
                }
                index.entry(dictionary.owner).or_insert(handle);
            }
        }
        index
    }

    /// Resolve an extension dictionary without scanning every object per call.
    pub(super) fn extension_dictionary_handle(&self, owner: Handle) -> Option<Handle> {
        let document = self.document;
        if let Some(entity) = document.get_entity(owner) {
            if let Some(handle) = entity.common().xdictionary_handle {
                return (!handle.is_null()).then_some(handle);
            }
        }
        if let Some(handle) = document.xdic_by_handle.get(&owner).copied() {
            return (!handle.is_null()).then_some(handle);
        }
        if let Some(handle) = match document.objects.get(&owner) {
            Some(ObjectType::Dictionary(value)) => value.xdictionary_handle,
            Some(ObjectType::Layout(value)) => value.xdictionary_handle,
            Some(ObjectType::XRecord(value)) => value.xdictionary_handle,
            Some(ObjectType::PlotSettings(value)) => value.xdictionary_handle,
            Some(ObjectType::VisualStyle(value)) => value.xdictionary_handle,
            Some(ObjectType::Material(value)) => value.xdictionary_handle,
            Some(ObjectType::ProxyObject(value)) => value.xdictionary_handle,
            _ => None,
        } {
            if !handle.is_null() {
                return Some(handle);
            }
        }
        if matches!(
            document.objects.get(&owner),
            Some(ObjectType::Dictionary(_))
        ) {
            return None;
        }
        self.xdic_owner_index.get(&owner).copied()
    }

    // ── Main entry point ────────────────────────────────────────────

    pub fn write(
        self,
    ) -> (
        Vec<u8>,
        HandleOffsets,
        Option<BoundingBox3D>,
        SabEntries,
    ) {
        let (output, handles, extents, sab_entries, _, _) = self.write_with_class_metadata();
        (output, handles, extents, sab_entries)
    }

    /// Write all objects and return the encoded records and their derived metadata.
    ///
    /// For AC1027+, ACIS entities (3DSOLID, REGION, BODY) are written with
    /// `acis_empty=true` in the entity stream; their SAB binary data is
    /// collected into `sab_entries` for writing into the `AcDb:AcDsPrototype_1b`
    /// section.
    pub(crate) fn write_with_class_metadata(
        mut self,
    ) -> (
        Vec<u8>,
        HandleOffsets,
        Option<BoundingBox3D>,
        SabEntries,
        HashMap<i16, i32>,
        bool,
    ) {
        // Compute model space extents for VPort view adjustment
        self.model_space_extents = self.compute_model_space_extents();

        // R2004+: 0x0DCA marker at the start
        if self.version.r2004_plus() {
            self.output.extend_from_slice(&0x0DCAi32.to_le_bytes());
        }

        // Debug bisection aid (ACADRUST_RAW_ALL): re-emit source records verbatim.
        self.preregister_raw_records();

        // Enqueue root dictionary for later.
        // If the header handle is NULL (e.g., after a DWG read where the
        // header reader failed to parse handles), scan document.objects to
        // find the root dictionary (a Dictionary with owner == NULL).
        let mut root_dict_handle = self.document.header.named_objects_dict_handle;
        if root_dict_handle.is_null() {
            root_dict_handle = self.find_root_dict_handle();
        }
        if !root_dict_handle.is_null() {
            self.object_queue.push_back(root_dict_handle);
        }

        // ── Table controls ──────────────────────────────────────
        self.write_block_control();
        self.write_table_control(
            self.document.layers.handle(),
            common::OBJ_LAYER_CONTROL,
            &self
                .document
                .layers
                .iter()
                .map(|l| l.handle)
                .collect::<Vec<_>>(),
        );
        self.write_text_style_control();
        self.write_ltype_control();
        self.write_table_control(
            self.document.views.handle(),
            common::OBJ_VIEW_CONTROL,
            &self
                .document
                .views
                .iter()
                .map(|v| v.handle)
                .collect::<Vec<_>>(),
        );
        self.write_table_control(
            self.document.ucss.handle(),
            common::OBJ_UCS_CONTROL,
            &self
                .document
                .ucss
                .iter()
                .map(|u| u.handle)
                .collect::<Vec<_>>(),
        );
        self.write_table_control(
            self.document.vports.handle(),
            common::OBJ_VPORT_CONTROL,
            &self
                .document
                .vports
                .iter()
                .map(|v| v.handle)
                .collect::<Vec<_>>(),
        );
        let mut appid_handles: Vec<_> = self
            .document
            .app_ids
            .iter()
            .map(|a| (a.name.eq_ignore_ascii_case("ACAD"), a.handle))
            .collect();
        appid_handles.sort_by_key(|(is_acad, _)| !*is_acad);
        self.write_table_control(
            self.document.app_ids.handle(),
            common::OBJ_APPID_CONTROL,
            &appid_handles
                .into_iter()
                .map(|(_, handle)| handle)
                .collect::<Vec<_>>(),
        );
        self.write_dimstyle_control();

        // R13-R2000 only: VPEntHdr control (viewport entity header table)
        if self.version.r13_15_only() {
            self.write_vpent_hdr_control();
        }

        // ── Table entries ───────────────────────────────────────
        self.write_layer_entries();
        self.write_text_style_entries();
        self.write_ltype_entries();
        self.write_view_entries();
        self.write_ucs_entries();
        self.write_vport_entries();
        self.write_appid_entries();
        self.write_dimstyle_entries();
        if self.version.r13_15_only() {
            self.write_vx_entries();
        }

        // ── Block entities ──────────────────────────────────────
        self.write_block_entities();
        self.write_retained_orphans();

        // ── Drain object queue ──────────────────────────────────
        self.write_objects();

        (
            self.output,
            self.handle_map,
            self.model_space_extents,
            self.sab_entries,
            self.class_instance_counts,
            self.class_counts_complete,
        )
    }

    /// Whether this version stores ACIS data externally (AcDsPrototype_1b section)
    /// rather than inline in the entity stream.
    /// Currently disabled: always write inline because the DWG reader doesn't yet
    /// parse the AcDsPrototype_1b section, which causes ACIS data loss on read-back.
    fn needs_acds_section(&self) -> bool {
        // R2013+ stores ACIS (3DSOLID/REGION/BODY/SURFACE) geometry in the
        // AcDsPrototype_1b section rather than inline in the entity stream.
        self.version.r2013_plus(self.dxf_version)
    }

    /// Find the root dictionary handle by scanning document.objects.
    ///
    /// The root dictionary is a Dictionary with `owner == Handle::NULL`.
    /// If multiple candidates exist, prefer the one with the most entries.
    fn find_root_dict_handle(&self) -> Handle {
        let mut best_handle = Handle::NULL;
        let mut best_entry_count = 0usize;

        #[expect(clippy::iter_over_hash_type, reason = "a tie goes to the highest handle")]
        for (handle, obj) in &self.document.objects {
            if let ObjectType::Dictionary(dict) = obj {
                if dict.owner.is_null()
                    && (dict.entries.len() > best_entry_count
                        || (dict.entries.len() == best_entry_count
                            && handle.value() > best_handle.value()))
                    {
                        best_handle = *handle;
                        best_entry_count = dict.entries.len();
                    }
            }
        }

        best_handle
    }

    /// Compute the bounding box of all entities in the *Model_Space block.
    fn compute_model_space_extents(&self) -> Option<BoundingBox3D> {
        let ms_block = self.document.block_records.get("*Model_Space")?;
        let mut extents: Option<BoundingBox3D> = None;
        for eh in &ms_block.entity_handles {
            if let Some(&idx) = self.document.entity_index.get(eh) {
                let bbox = self.document.entities[idx].as_entity().bounding_box();
                extents = Some(match extents {
                    Some(existing) => existing.merge(&bbox),
                    None => bbox,
                });
            }
        }
        extents
    }

    // ── Table control writers ───────────────────────────────────────

    /// Generic table control object: type code, count, soft-owner handles.
    fn write_table_control(
        &mut self,
        table_handle: Handle,
        type_code: i16,
        entry_handles: &[Handle],
    ) {
        // Owner is always 0 for table controls (owned by header)
        self.write_common_non_entity_data(type_code, table_handle, Handle::NULL, &[], &None);

        // Entry count
        self.writer.write_bit_long(entry_handles.len() as i32);

        // Entry handles (soft ownership)
        for h in entry_handles {
            self.writer
                .write_handle(DwgReferenceType::SoftOwnership, h.value());
        }

        self.register_object(table_handle);
    }

    /// BLOCK_CONTROL — special: excludes *Model_Space and *Paper_Space
    /// from the count, writes them as hard-owner references at the end.
    fn write_block_control(&mut self) {
        let table_handle = self.document.block_records.handle();

        self.write_common_non_entity_data(
            common::OBJ_BLOCK_CONTROL,
            table_handle,
            Handle::NULL,
            &[],
            &None,
        );

        // Gather handles
        let mut regular: Vec<Handle> = Vec::new();
        let mut ms_handle = Handle::NULL;
        let ps_handle = self.paper_space_block_handle;

        for br in self.document.block_records.iter() {
            if br.name.eq_ignore_ascii_case("*Model_Space") {
                ms_handle = br.handle;
            }
        }
        regular.extend(control_order(self.document, ps_handle).map(|br| br.handle));

        // Count excludes model/paper space
        self.writer.write_bit_long(regular.len() as i32);

        for h in &regular {
            self.writer
                .write_handle(DwgReferenceType::SoftOwnership, h.value());
        }

        // *Model_Space, *Paper_Space (hard owner)
        self.writer
            .write_handle(DwgReferenceType::HardOwnership, ms_handle.value());
        self.writer
            .write_handle(DwgReferenceType::HardOwnership, ps_handle.value());

        self.register_object(table_handle);
    }

    /// STYLE_CONTROL
    fn write_text_style_control(&mut self) {
        let handles: Vec<Handle> = self.document.text_styles.iter().map(|s| s.handle).collect();
        self.write_table_control(
            self.document.text_styles.handle(),
            common::OBJ_STYLE_CONTROL,
            &handles,
        );
    }

    /// LTYPE_CONTROL — special: excludes ByLayer/ByBlock from count.
    fn write_ltype_control(&mut self) {
        let table_handle = self.document.line_types.handle();
        self.write_common_non_entity_data(
            common::OBJ_LTYPE_CONTROL,
            table_handle,
            Handle::NULL,
            &[],
            &None,
        );

        let mut regular = Vec::new();
        let mut byblock_handle = Handle::NULL;
        let mut bylayer_handle = Handle::NULL;

        for lt in self.document.line_types.iter() {
            if lt.name.eq_ignore_ascii_case("ByBlock") {
                byblock_handle = lt.handle;
            } else if lt.name.eq_ignore_ascii_case("ByLayer") {
                bylayer_handle = lt.handle;
            } else {
                regular.push(lt.handle);
            }
        }

        self.writer.write_bit_long(regular.len() as i32);
        for h in &regular {
            self.writer
                .write_handle(DwgReferenceType::SoftOwnership, h.value());
        }
        // ByBlock, ByLayer (hard owner)
        self.writer
            .write_handle(DwgReferenceType::HardOwnership, byblock_handle.value());
        self.writer
            .write_handle(DwgReferenceType::HardOwnership, bylayer_handle.value());

        self.register_object(table_handle);
    }

    /// DIMSTYLE_CONTROL — R2000+ also stores a list of hard pointers.
    fn write_dimstyle_control(&mut self) {
        let styles = &self.document.dim_styles;
        let table_handle = styles.handle();

        self.write_common_non_entity_data(
            common::OBJ_DIMSTYLE_CONTROL,
            table_handle,
            Handle::NULL,
            &[],
            &None,
        );

        self.writer.write_bit_long(styles.len() as i32);
        for style in styles.iter() {
            self.writer
                .write_handle(DwgReferenceType::SoftOwnership, style.handle.value());
        }

        if self.version.r2000_plus() {
            let mut count = 0;
            for &handle in &self.document.header.dimstyle_control_pointers {
                if !handle.is_null() && styles.iter().any(|style| style.handle == handle) {
                    self.writer
                        .write_handle(DwgReferenceType::HardPointer, handle.value());
                    count += 1;
                    if count == u8::MAX {
                        break;
                    }
                }
            }
            // The main stream's count byte precedes both lists in the handle stream.
            self.writer.write_byte(count);
        }

        self.register_object(table_handle);
    }

    /// VPENT_HDR_CONTROL — R13-R2000 only.
    /// Viewport entity header table control.
    /// The header section references this via hard-ownership handle.
    fn write_vpent_hdr_control(&mut self) {
        let table_handle = self.document.vx_table.handle();
        if table_handle.is_null() {
            return;
        }

        let mut handles = self.document.vx_control_entries.clone();
        for record in self.document.vx_table.iter() {
            if !handles.contains(&record.handle) {
                handles.push(record.handle);
            }
        }

        self.write_common_non_entity_data(
            common::OBJ_VPENT_HDR_CONTROL,
            table_handle,
            Handle::NULL,
            &[],
            &None,
        );
        self.writer.write_bit_short(handles.len() as i16);
        for handle in &handles {
            self.writer
                .write_handle(DwgReferenceType::SoftOwnership, handle.value());
        }
        self.register_object(table_handle);
    }

    // ── Table entry writers ─────────────────────────────────────────

    fn write_vx_entries(&mut self) {
        let entries: Vec<_> = self.document.vx_table.iter().cloned().collect();
        for entry in &entries {
            self.write_vx_entry(entry);
        }
    }

    fn write_vx_entry(&mut self, entry: &crate::tables::VxTableRecord) {
        self.write_common_non_entity_data(
            common::OBJ_VPENT_HDR,
            entry.handle,
            self.document.vx_table.handle(),
            &[],
            &None,
        );

        self.writer.write_variable_text(&entry.name);
        self.writer.write_bit(entry.is_xref_reference);
        self.writer
            .write_bit_short(if entry.is_xref_resolved { 256 } else { 0 });
        self.writer.write_bit(entry.is_xref_dependent);
        self.writer.write_bit(entry.is_on);
        self.writer
            .write_handle(DwgReferenceType::HardPointer, entry.xref_handle.value());
        self.writer
            .write_handle(DwgReferenceType::SoftPointer, entry.viewport.value());
        self.writer
            .write_handle(DwgReferenceType::HardPointer, entry.previous_entry.value());
        self.register_object(entry.handle);
    }

    fn write_layer_entries(&mut self) {
        let entries: Vec<_> = self.document.layers.iter().cloned().collect();
        for layer in &entries {
            self.write_layer(layer);
        }
    }

    fn write_layer(&mut self, layer: &crate::tables::Layer) {
        let transparency_app = self.document.app_ids.get("AcCmTransparency");
        let source_alpha = self
            .existing_xdata_values(layer.handle, "AcCmTransparency")
            .and_then(|values| values.into_iter().find_map(|value| match value {
                crate::xdata::XDataValue::Integer32(alpha) => Some(alpha),
                _ => None,
            }));
        let transparency_eed = transparency_app.and_then(|app| {
            // Packed zero and explicit opaque are distinct source representations.
            // An unchanged record already goes through the ordinary XDATA path.
            let unchanged = source_alpha.and_then(|alpha| {
                crate::types::Transparency::from_layer_alpha_value(alpha as u32)
            }) == Some(layer.transparency);
            (!unchanged && (!layer.transparency.is_opaque() || source_alpha.is_some())).then(|| {
                let mut bytes = vec![71];
                bytes.extend_from_slice(&layer.transparency.to_dxf_value().to_le_bytes());
                (app.handle.value(), bytes)
            })
        });
        // A description is stored the same way, under its own application,
        // as two strings of which the second is the text. Encoded through the
        // EED codec rather than by hand: a DWG string carries a length and a
        // code page, and from R2007 it is UTF-16.
        let description_eed = self
            .document
            .app_ids
            .get(crate::tables::layer::LAYER_DESCRIPTION_APP)
            .and_then(|app| {
                let source_description = self
                    .existing_xdata_values(
                        layer.handle,
                        crate::tables::layer::LAYER_DESCRIPTION_APP,
                    )
                    .and_then(|values| {
                        values.into_iter().filter_map(|value| match value {
                            crate::xdata::XDataValue::String(text) => Some(text),
                            _ => None,
                        }).nth(1)
                    });
                // Replacing an unchanged block moves it behind the verbatim ones.
                (source_description.as_deref().unwrap_or_default() != layer.description).then(|| {
                    let code_page = crate::io::dxf::code_page::dwg_code_page_index(
                        &self.document.header.code_page,
                    );
                    let encoding =
                        crate::io::dxf::code_page::encoding_from_dwg_code_page(code_page);
                    let values = [
                        crate::xdata::XDataValue::String(String::new()),
                        crate::xdata::XDataValue::String(layer.description.clone()),
                    ];
                    let bytes = crate::io::dwg::eed_codec::encode_values_with_encoding(
                        self.version.r2007_plus(),
                        &values,
                        encoding,
                        code_page,
                        |_| 0,
                    );
                    (app.handle.value(), bytes)
                })
            });

        let extra_eed: Vec<_> = transparency_eed
            .into_iter()
            .chain(description_eed)
            .collect();
        self.write_common_non_entity_data_eed(
            common::OBJ_LAYER,
            layer.handle,
            self.document.layers.handle(),
            &[],
            &None,
            extra_eed,
        );

        // Entry name
        self.writer.write_variable_text(&layer.name);

        // Xref-dependant bit
        self.write_xref_dependant_bit_value(layer.flags.xref_dependent);

        if self.version.r2000_plus() {
            let lw_index = layer.line_weight.to_dwg_index() as i16;
            let mut values: i16 = (lw_index & 0x1F) << 5; // lineweight in bits 5..9

            if layer.flags.frozen {
                values |= 0b0001;
            }
            // "off" flag goes in bit 1 (inverted: on → bit clear)
            if layer.flags.off {
                values |= 0b0010;
            }
            if layer.flags.frozen_in_new_viewport {
                values |= 0b0100;
            }
            if layer.flags.locked {
                values |= 0b1000;
            }
            if layer.is_plottable {
                values |= 0b10000;
            }
            self.writer.write_bit_short(values);
        } else {
            self.writer.write_bit(layer.flags.frozen);
            self.writer.write_bit(layer.flags.off); // off flag (0=on, 1=off, same as R2000+)
            self.writer.write_bit(layer.flags.frozen_in_new_viewport);
            self.writer.write_bit(layer.flags.locked);
        }

        // Color (CMC)
        self.writer.write_cm_color_with_names(
            &layer.color,
            layer.color_name.as_deref(),
            layer.book_name.as_deref(),
        );

        // External reference block handle
        self.writer.write_handle(
            DwgReferenceType::HardPointer,
            layer.xref_block_record_handle.value(),
        );

        if self.version.r2000_plus() {
            // Plotstyle handle
            self.writer.write_handle(
                DwgReferenceType::HardPointer,
                layer.plotstyle_handle.value(),
            );
        }

        if self.version.r2007_plus() {
            // Material handle
            let material = if self.is_writable_object(&layer.material) {
                layer.material
            } else {
                Handle::NULL
            };
            self.writer
                .write_handle(DwgReferenceType::HardPointer, material.value());
        }

        // Linetype handle — look up by name
        let lt_handle = self
            .document
            .line_types
            .get(&layer.line_type)
            .map(|lt| lt.handle)
            .unwrap_or(Handle::NULL);
        self.writer
            .write_handle(DwgReferenceType::HardPointer, lt_handle.value());

        if self.version.r2013_plus(self.dxf_version) {
            self.writer.write_handle(DwgReferenceType::HardPointer, 0);
        }

        self.register_object(layer.handle);
    }

    fn write_text_style_entries(&mut self) {
        let entries: Vec<_> = self
            .document
            .text_styles
            .iter().cloned()
            .collect();
        let shape_files = crate::io::dwg::dwg_writer::unnamed_shape_styles(self.document);
        for style in &entries {
            self.write_text_style(style, shape_files.contains(&style.handle));
        }
    }

    /// `as_shape_file`: an unnamed STYLE that linetype shape segments draw
    /// from, written with the shape-file flag (#370).
    fn write_text_style(&mut self, style: &crate::tables::TextStyle, as_shape_file: bool) {
        let mut eed: Vec<(u64, Vec<u8>)> = self
            .annotative_eed_block_for_handle(style.handle, style.annotative)
            .into_iter()
            .collect();
        // The TrueType typeface goes in `ACAD` EED; the record has no field.
        if !style.true_type_font.trim().is_empty() {
            if let Some(app) = self.document.app_ids.get("ACAD") {
                eed.push((
                    app.handle.value(),
                    crate::io::dwg::typeface_eed::encode(
                        self.version.r2007_plus(),
                        style.true_type_font.trim(),
                        style.true_type_font_flags,
                        crate::io::dxf::code_page::dwg_code_page_index(
                            &self.document.header.code_page,
                        ),
                    ),
                ));
            }
        }
        self.write_common_non_entity_data_eed(
            common::OBJ_STYLE,
            style.handle,
            self.document.text_styles.handle(),
            &[],
            &None,
            eed,
        );

        // Entry name
        self.writer.write_variable_text(&style.name);

        // Xref-dependent flag
        self.write_xref_dependant_bit_value(style.xref_dependent);

        // Shape file flag
        self.writer.write_bit(style.is_shape_file || as_shape_file);
        // Vertical flag
        self.writer.write_bit(style.is_vertical);

        // Fixed height
        self.writer.write_bit_double(style.height);
        // Width factor
        self.writer.write_bit_double(style.width_factor);
        // Oblique angle
        self.writer.write_bit_double(style.oblique_angle);
        // Generation (mirror flags: 2 = backward, 4 = upside down)
        let generation = (if style.flags.backward { 2u8 } else { 0 })
            | (if style.flags.upside_down { 4u8 } else { 0 });
        self.writer.write_byte(generation);
        // Last height (must be > 0; use effective_last_height)
        self.writer.write_bit_double(style.effective_last_height());
        // Font name
        self.writer.write_variable_text(&style.font_file);
        // Big font name
        self.writer.write_variable_text(&style.big_font_file);

        // External reference block handle (hard pointer)
        self.writer.write_handle(
            DwgReferenceType::HardPointer,
            style.xref_block_record_handle.value(),
        );

        self.register_object(style.handle);
    }

    fn write_ltype_entries(&mut self) {
        let entries: Vec<_> = self
            .document
            .line_types
            .iter().cloned()
            .collect();
        for lt in &entries {
            self.write_line_type(lt);
        }
    }

    fn write_line_type(&mut self, ltype: &crate::tables::LineType) {
        self.write_common_non_entity_data(
            common::OBJ_LTYPE,
            ltype.handle,
            self.document.line_types.handle(),
            &[],
            &None,
        );

        // Entry name
        self.writer.write_variable_text(&ltype.name);
        // Xref-dependent flag (linetypes that came in through an xref keep it,
        // otherwise AUDIT renames every "xref|name" record).
        self.write_xref_dependant_bit_value(ltype.xref_dependent);
        // Description
        self.writer.write_variable_text(&ltype.description);
        // Pattern length
        self.writer.write_bit_double(ltype.pattern_length);
        // Alignment
        self.writer.write_byte(b'A');
        // Num dashes
        self.writer.write_byte(ltype.elements.len() as u8);

        let unicode_text = self.version.r2007_plus();
        let mut text_area = if unicode_text {
            ltype
                .elements
                .iter()
                .any(|seg| seg.complex.as_ref().is_some_and(|cx| cx.is_text()))
                .then(|| vec![0u8; 512])
        } else {
            Some(vec![0u8; 256])
        };
        let mut text_cursor = if self.dxf_version <= DxfVersion::AC1014 {
            1usize
        } else {
            0usize
        };
        let mut shape_numbers = Vec::with_capacity(ltype.elements.len());
        let mut shape_flags = Vec::with_capacity(ltype.elements.len());

        for seg in &ltype.elements {
            let c = seg.complex.as_ref();
            let flags = if let Some(cx) = c {
                let mut f: i16 = cx.source_flags as i16;
                f &= !(0x01 | 0x02 | 0x04 | 0x08);
                if cx.is_absolute_rotation() {
                    f |= 0x01;
                }
                if cx.is_upright() {
                    f |= 0x08;
                }
                if cx.is_text() {
                    f |= 0x02;
                }
                if cx.is_shape() {
                    f |= 0x04;
                }
                f
            } else {
                0
            };
            shape_flags.push(flags);

            let mut shape_number = c.and_then(|cx| cx.shape_number()).unwrap_or(0);
            if let (Some(cx), Some(area)) = (c, text_area.as_mut()) {
                if let Some(text) = cx.text().filter(|text| !text.is_empty()) {
                    let bytes = if unicode_text {
                        text.encode_utf16()
                            .flat_map(u16::to_le_bytes)
                            .collect::<Vec<_>>()
                    } else {
                        self.writer.encode_legacy_text(text)
                    };
                    let terminator_len = if unicode_text { 2 } else { 1 };
                    if text_cursor + bytes.len() + terminator_len <= area.len() {
                        // R2007+ counts the offset in UTF-16 code units, earlier versions in bytes
                        shape_number = (if unicode_text { text_cursor / 2 } else { text_cursor }) as i16;
                        area[text_cursor..text_cursor + bytes.len()].copy_from_slice(&bytes);
                        text_cursor += bytes.len() + terminator_len;
                    } else {
                        shape_number = 0;
                    }
                }
            }
            shape_numbers.push(shape_number);
        }

        for ((seg, shape_number), flags) in
            ltype.elements.iter().zip(shape_numbers).zip(shape_flags)
        {
            let c = seg.complex.as_ref();
            self.writer.write_bit_double(seg.length);
            self.writer.write_bit_short(shape_number);
            self.writer
                .write_raw_double(c.map_or(0.0, |cx| cx.offset[0]));
            self.writer
                .write_raw_double(c.map_or(0.0, |cx| cx.offset[1]));
            self.writer.write_bit_double(c.map_or(1.0, |cx| cx.scale));
            self.writer
                .write_bit_double(c.map_or(0.0, |cx| cx.rotation));
            self.writer.write_bit_short(flags);
        }

        // R2004- always carries 256 encoded bytes. R2007+ carries 512
        // UTF-16LE bytes only when at least one text segment exists.
        if let Some(area) = text_area {
            for byte in area {
                self.writer.write_byte(byte);
            }
        }

        // External reference block handle
        self.writer.write_handle(
            DwgReferenceType::HardPointer,
            ltype.xref_block_record_handle.value(),
        );

        // Shape file handles for each segment
        for seg in &ltype.elements {
            let sh = seg.complex.as_ref().map_or(0, |cx| cx.style_handle.value());
            self.writer.write_handle(DwgReferenceType::HardPointer, sh);
        }

        self.register_object(ltype.handle);
    }

    fn write_view_entries(&mut self) {
        let entries: Vec<_> = self.document.views.iter().cloned().collect();
        for view in &entries {
            self.write_view(view);
        }
    }

    fn write_view(&mut self, view: &crate::tables::View) {
        self.write_common_non_entity_data(
            common::OBJ_VIEW,
            view.handle,
            self.document.views.handle(),
            &[],
            &None,
        );

        self.writer.write_variable_text(&view.name);
        self.write_xref_table_flags(view.xref_reference, view.xref_resolved, view.xref_dependent);

        self.writer.write_bit_double(view.height);
        self.writer.write_bit_double(view.width);
        self.writer.write_2raw_double(crate::types::Vector2 {
            x: view.center.x,
            y: view.center.y,
        });
        self.writer.write_3bit_double(view.target);
        self.writer.write_3bit_double(view.direction);
        self.writer.write_bit_double(view.twist_angle);
        self.writer.write_bit_double(view.lens_length);
        self.writer.write_bit_double(view.front_clip);
        self.writer.write_bit_double(view.back_clip);

        // View mode (4 bits)
        self.writer.write_bit(view.perspective);
        self.writer.write_bit(view.front_clipping);
        self.writer.write_bit(view.back_clipping);
        // Set when the front clip is at the eye: the opposite of DXF bit 16.
        self.writer.write_bit(!view.front_clip_at_eye);

        if self.version.r2000_plus() {
            self.writer.write_byte(view.render_mode.to_value() as u8);
        }

        if self.version.r2007_plus() {
            self.writer.write_bit(view.use_default_lights);
            self.writer.write_byte(view.default_lighting_type as u8);
            self.writer.write_bit_double(view.brightness);
            self.writer.write_bit_double(view.contrast);
            self.writer.write_cm_color(&view.ambient_color);
        }

        self.writer.write_bit(view.paper_space);

        if self.version.r2000_plus() {
            self.writer.write_bit(view.ucs_associated);
            if view.ucs_associated {
                self.writer.write_3bit_double(view.ucs_origin);
                self.writer.write_3bit_double(view.ucs_x_axis);
                self.writer.write_3bit_double(view.ucs_y_axis);
                self.writer.write_bit_double(view.ucs_elevation);
                self.writer.write_bit_short(view.ucs_ortho_type);
            }
        }

        if self.version.r2007_plus() {
            self.writer.write_bit(view.camera_plottable);
        }

        self.writer
            .write_handle(DwgReferenceType::HardPointer, view.xref_handle.value());

        if self.version.r2007_plus() {
            self.writer.write_handle(
                DwgReferenceType::SoftPointer,
                view.background_handle.value(),
            );
            self.writer.write_handle(
                DwgReferenceType::HardPointer,
                view.visual_style_handle.value(),
            );
            self.writer
                .write_handle(DwgReferenceType::HardOwnership, view.sun_handle.value());
        }

        if self.version.r2000_plus() && view.ucs_associated {
            self.writer
                .write_handle(DwgReferenceType::HardPointer, view.named_ucs_handle.value());
            self.writer
                .write_handle(DwgReferenceType::HardPointer, view.base_ucs_handle.value());
        }

        if self.version.r2007_plus() {
            self.writer.write_handle(
                DwgReferenceType::SoftPointer,
                view.live_section_handle.value(),
            );
        }

        self.register_object(view.handle);
    }

    fn write_ucs_entries(&mut self) {
        let entries: Vec<_> = self.document.ucss.iter().cloned().collect();
        for ucs in &entries {
            self.write_ucs(ucs);
        }
    }

    fn write_ucs(&mut self, ucs: &crate::tables::Ucs) {
        self.write_common_non_entity_data(
            common::OBJ_UCS,
            ucs.handle,
            self.document.ucss.handle(),
            &[],
            &None,
        );

        self.writer.write_variable_text(&ucs.name);
        self.write_xref_table_flags(ucs.xref_reference, ucs.xref_resolved, ucs.xref_dependent);

        self.writer.write_3bit_double(ucs.origin);
        self.writer.write_3bit_double(ucs.x_axis);
        self.writer.write_3bit_double(ucs.y_axis);

        if self.version.r2000_plus() {
            self.writer.write_bit_double(ucs.elevation);
            self.writer.write_bit_short(ucs.ortho_view_type);
            self.writer.write_bit_short(ucs.ortho_type);
        }

        self.writer
            .write_handle(DwgReferenceType::HardPointer, ucs.xref_handle.value());

        if self.version.r2000_plus() {
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ucs.base_ucs_handle.value());
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ucs.named_ucs_handle.value());
        }

        self.register_object(ucs.handle);
    }

    fn write_vport_entries(&mut self) {
        let entries: Vec<_> = self.document.vports.iter().cloned().collect();
        for vp in &entries {
            self.write_vport(vp);
        }
    }

    fn write_vport(&mut self, vport: &crate::tables::VPort) {
        self.write_common_non_entity_data(
            common::OBJ_VPORT,
            vport.handle,
            self.document.vports.handle(),
            &[],
            &None,
        );

        // Common: Entry name TV 2
        self.writer.write_variable_text(&vport.name);
        self.write_xref_table_flags(
            vport.xref_reference,
            vport.xref_resolved,
            vport.xref_dependent,
        );

        // View height BD 40
        self.writer.write_bit_double(vport.view_height);
        // Aspect ratio BD 41 — DWG stores aspect_ratio * view_height
        // (R13 quirk; reader divides by view_height to get actual ratio)
        self.writer
            .write_bit_double(vport.aspect_ratio * vport.view_height);
        // View Center 2RD 12
        self.writer.write_2raw_double(crate::types::Vector2 {
            x: vport.view_center.x,
            y: vport.view_center.y,
        });
        // View target 3BD 17
        self.writer.write_3bit_double(vport.view_target);
        // View dir 3BD 16
        self.writer.write_3bit_double(vport.view_direction);
        // View twist BD 51
        self.writer.write_bit_double(vport.view_twist);
        // Lens length BD 42
        self.writer.write_bit_double(vport.lens_length);
        // Front clip BD 43
        self.writer.write_bit_double(vport.front_clip);
        // Back clip BD 44
        self.writer.write_bit_double(vport.back_clip);

        // View mode X 71 — 4 bits: 0123
        self.writer.write_bit(vport.perspective);
        self.writer.write_bit(vport.front_clipping);
        self.writer.write_bit(vport.back_clipping);
        self.writer.write_bit(vport.front_clip_at_eye);

        // R2000+: Render Mode RC 281
        if self.version.r2000_plus() {
            self.writer.write_byte(vport.render_mode.to_value() as u8);
        }

        // R2007+: lighting
        if self.version.r2007_plus() {
            // Use default lights B 292
            self.writer.write_bit(vport.use_default_lights);
            // Default lighting type RC 282
            self.writer.write_byte(vport.default_lighting_type as u8);
            // Brightness BD 141
            self.writer.write_bit_double(vport.brightness);
            // Contrast BD 142
            self.writer.write_bit_double(vport.contrast);
            // Ambient Color CMC 63
            self.writer.write_cm_color(&vport.ambient_color);
        }

        // Common: Lower left 2RD 10
        self.writer.write_2raw_double(crate::types::Vector2 {
            x: vport.lower_left.x,
            y: vport.lower_left.y,
        });
        // Common: Upper right 2RD 11
        self.writer.write_2raw_double(crate::types::Vector2 {
            x: vport.upper_right.x,
            y: vport.upper_right.y,
        });

        // UCSFOLLOW B 71
        self.writer.write_bit(vport.ucsfollow);
        // Circle zoom BS 72
        self.writer.write_bit_short(vport.circle_zoom);
        // Fast zoom B 73
        self.writer.write_bit(vport.fast_zoom);
        // UCSICON X 74 — 2 individual bits
        self.writer.write_bit(vport.ucsicon_lower);
        self.writer.write_bit(vport.ucsicon_origin);
        // Grid on/off B 76
        self.writer.write_bit(vport.grid_on);
        // Grid spacing 2RD 15
        self.writer.write_2raw_double(crate::types::Vector2 {
            x: vport.grid_spacing.x,
            y: vport.grid_spacing.y,
        });
        // Snap on/off B 75
        self.writer.write_bit(vport.snap_on);
        // Snap style B 77
        self.writer.write_bit(vport.snap_style);
        // Snap isopair BS 78
        self.writer.write_bit_short(vport.snap_isopair);
        // Snap rot BD 50
        self.writer.write_bit_double(vport.snap_rotation);
        // Snap base 2RD 13
        self.writer.write_2raw_double(crate::types::Vector2 {
            x: vport.snap_base.x,
            y: vport.snap_base.y,
        });
        // Snap spacing 2RD 14
        self.writer.write_2raw_double(crate::types::Vector2 {
            x: vport.snap_spacing.x,
            y: vport.snap_spacing.y,
        });

        // R2000+
        if self.version.r2000_plus() {
            self.writer.write_bit(vport.ucs_at_origin);
            self.writer.write_bit(vport.ucs_per_viewport);
            self.writer.write_3bit_double(vport.ucs_origin);
            self.writer.write_3bit_double(vport.ucs_x_axis);
            self.writer.write_3bit_double(vport.ucs_y_axis);
            self.writer.write_bit_double(vport.ucs_elevation);
            self.writer.write_bit_short(vport.ucs_ortho_type);
        }

        // R2007+
        if self.version.r2007_plus() {
            // Grid flags BS 60 — adaptive grid enabled
            self.writer.write_bit_short(vport.grid_flags.to_bits());
            // Grid major BS 61
            self.writer.write_bit_short(vport.grid_major);
        }

        // Common: External reference block handle (hard pointer)
        self.writer
            .write_handle(DwgReferenceType::HardPointer, vport.xref_handle.value());

        // R2007+
        if self.version.r2007_plus() {
            // Background handle H 332 soft pointer (code 4)
            self.writer.write_handle(
                DwgReferenceType::SoftPointer,
                vport.background_handle.value(),
            );
            // Visual Style handle H 348 hard pointer (code 5)
            self.writer.write_handle(
                DwgReferenceType::HardPointer,
                vport.visual_style_handle.value(),
            );
            // Sun handle H 361 hard owner (code 3)
            self.writer
                .write_handle(DwgReferenceType::HardOwnership, vport.sun_handle.value());
        }

        // R2000+
        if self.version.r2000_plus() {
            // Named UCS Handle H 345 hard pointer
            self.writer.write_handle(
                DwgReferenceType::HardPointer,
                vport.named_ucs_handle.value(),
            );
            // Base UCS Handle H 346 hard pointer
            self.writer
                .write_handle(DwgReferenceType::HardPointer, vport.base_ucs_handle.value());
        }

        self.register_object(vport.handle);
    }

    fn write_appid_entries(&mut self) {
        let mut entries: Vec<_> = self.document.app_ids.iter().collect();
        entries.sort_by_key(|app| !app.name.eq_ignore_ascii_case("ACAD"));
        for app in entries {
            self.write_appid(app);
        }
    }

    fn write_appid(&mut self, app: &crate::tables::AppId) {
        self.write_common_non_entity_data(
            common::OBJ_APPID,
            app.handle,
            self.document.app_ids.handle(),
            &[],
            &None,
        );

        self.writer.write_variable_text(&app.file_name());
        self.write_xref_table_flags(app.xref_reference, app.xref_resolved, app.xref_dependent);

        // Unknown byte (group 71)
        self.writer.write_byte(0);

        // A detached block must not leave a dangling hard pointer.
        let block = app.xref_block_record_handle.value();
        let target = if block != 0 && self.live_handles.contains(&block) {
            block
        } else {
            0
        };
        self.writer.write_handle(DwgReferenceType::HardPointer, target);

        self.register_object(app.handle);
    }

    fn write_dimstyle_entries(&mut self) {
        let entries: Vec<_> = self.document.dim_styles.iter().cloned().collect();
        for ds in &entries {
            self.write_dimstyle(ds);
        }
    }

    fn write_dimstyle(&mut self, ds: &crate::tables::DimStyle) {
        let dimclrd_color = ds
            .dimclrd_true_color
            .unwrap_or_else(|| crate::types::Color::from_index(ds.dimclrd));
        let dimclre_color = ds
            .dimclre_true_color
            .unwrap_or_else(|| crate::types::Color::from_index(ds.dimclre));
        let dimclrt_color = ds
            .dimclrt_true_color
            .unwrap_or_else(|| crate::types::Color::from_index(ds.dimclrt));
        let dimtfillclr_color = ds
            .dimtfillclr_true_color
            .unwrap_or_else(|| crate::types::Color::from_index(ds.dimtfillclr));
        let anno = self.annotative_eed_block_for_handle(ds.handle, ds.annotative);
        self.write_common_non_entity_data_eed(
            common::OBJ_DIMSTYLE,
            ds.handle,
            self.document.dim_styles.handle(),
            &[],
            &None,
            anno.into_iter().collect(),
        );

        // Common: Entry name TV 2
        self.writer.write_variable_text(&ds.name);
        self.write_xref_table_flags(ds.xref_reference, ds.xref_resolved, ds.xref_dependent);

        // ── R13/R14 Only: DimStyle fields ───────────────────────────
        // These fields are ONLY written for R13/R14 (not R2000+).
        // Field order matches the reference writeDimensionStyle() R13_14Only block.
        if self.version.r13_14_only() {
            // DIMTOL B 71
            self.writer.write_bit(ds.dimtol);
            // DIMLIM B 72
            self.writer.write_bit(ds.dimlim);
            // DIMTIH B 73
            self.writer.write_bit(ds.dimtih);
            // DIMTOH B 74
            self.writer.write_bit(ds.dimtoh);
            // DIMSE1 B 75
            self.writer.write_bit(ds.dimse1);
            // DIMSE2 B 76
            self.writer.write_bit(ds.dimse2);
            // DIMALT B 170
            self.writer.write_bit(ds.dimalt);
            // DIMTOFL B 172
            self.writer.write_bit(ds.dimtofl);
            // DIMSAH B 173
            self.writer.write_bit(ds.dimsah);
            // DIMTIX B 174
            self.writer.write_bit(ds.dimtix);
            // DIMSOXD B 175
            self.writer.write_bit(ds.dimsoxd);
            // DIMALTD RC 171
            self.writer.write_byte(ds.dimaltd as u8);
            // DIMZIN RC 78
            self.writer.write_byte(ds.dimzin as u8);
            // DIMSD1 B 281
            self.writer.write_bit(ds.dimsd1);
            // DIMSD2 B 282
            self.writer.write_bit(ds.dimsd2);
            // DIMTOLJ RC 283
            self.writer.write_byte(ds.dimtolj as u8);
            // DIMJUST RC 280
            self.writer.write_byte(ds.dimjust as u8);
            // DIMFIT RC 287
            self.writer.write_byte(ds.dimfit as u8);
            // DIMUPT B 288
            self.writer.write_bit(ds.dimupt);
            // DIMTZIN RC 284
            self.writer.write_byte(ds.dimtzin as u8);
            // DIMALTZ RC 285
            self.writer.write_byte(ds.dimaltz as u8);
            // DIMALTTZ RC 286
            self.writer.write_byte(ds.dimalttz as u8);
            // DIMTAD RC 77
            self.writer.write_byte(ds.dimtad as u8);
            // DIMUNIT BS 270
            self.writer.write_bit_short(ds.dimunit);
            // DIMAUNIT BS 275
            self.writer.write_bit_short(ds.dimaunit);
            // DIMDEC BS 271
            self.writer.write_bit_short(ds.dimdec);
            // DIMTDEC BS 272
            self.writer.write_bit_short(ds.dimtdec);
            // DIMALTU BS 273
            self.writer.write_bit_short(ds.dimaltu);
            // DIMALTTD BS 274
            self.writer.write_bit_short(ds.dimalttd);
            // DIMSCALE BD 40
            self.writer.write_bit_double(ds.dimscale);
            // DIMASZ BD 41
            self.writer.write_bit_double(ds.dimasz);
            // DIMEXO BD 42
            self.writer.write_bit_double(ds.dimexo);
            // DIMDLI BD 43
            self.writer.write_bit_double(ds.dimdli);
            // DIMEXE BD 44
            self.writer.write_bit_double(ds.dimexe);
            // DIMRND BD 45
            self.writer.write_bit_double(ds.dimrnd);
            // DIMDLE BD 46
            self.writer.write_bit_double(ds.dimdle);
            // DIMTP BD 47
            self.writer.write_bit_double(ds.dimtp);
            // DIMTM BD 48
            self.writer.write_bit_double(ds.dimtm);
            // DIMTXT BD 140
            self.writer.write_bit_double(ds.dimtxt);
            // DIMCEN BD 141
            self.writer.write_bit_double(ds.dimcen);
            // DIMTSZ BD 142
            self.writer.write_bit_double(ds.dimtsz);
            // DIMALTF BD 143
            self.writer.write_bit_double(ds.dimaltf);
            // DIMLFAC BD 144
            self.writer.write_bit_double(ds.dimlfac);
            // DIMTVP BD 145
            self.writer.write_bit_double(ds.dimtvp);
            // DIMTFAC BD 146
            self.writer.write_bit_double(ds.dimtfac);
            // DIMGAP BD 147
            self.writer.write_bit_double(ds.dimgap);
            // DIMPOST T 3
            self.writer.write_variable_text(&ds.dimpost);
            // DIMAPOST T 4
            self.writer.write_variable_text(&ds.dimapost);
            // DIMBLK T 5
            self.writer.write_variable_text(&ds.dimblk_name);
            // DIMBLK1 T 6
            self.writer.write_variable_text(&ds.dimblk1_name);
            // DIMBLK2 T 7
            self.writer.write_variable_text(&ds.dimblk2_name);
            // DIMCLRD BS 176
            self.writer.write_cm_color(&dimclrd_color);
            // DIMCLRE BS 177
            self.writer.write_cm_color(&dimclre_color);
            // DIMCLRT BS 178
            self.writer.write_cm_color(&dimclrt_color);
        }

        // ── R2000+ DimStyle fields ──────────────────────────────────
        // Field order, data types, and version guards match the reference implementation
        // DwgObjectWriter.writeDimensionStyle() exactly.
        if self.version.r2000_plus() {
            // DIMPOST TV 3
            self.writer.write_variable_text(&ds.dimpost);
            // DIMAPOST TV 4
            self.writer.write_variable_text(&ds.dimapost);
            // DIMSCALE BD 40
            self.writer.write_bit_double(ds.dimscale);
            // DIMASZ BD 41
            self.writer.write_bit_double(ds.dimasz);
            // DIMEXO BD 42
            self.writer.write_bit_double(ds.dimexo);
            // DIMDLI BD 43
            self.writer.write_bit_double(ds.dimdli);
            // DIMEXE BD 44
            self.writer.write_bit_double(ds.dimexe);
            // DIMRND BD 45
            self.writer.write_bit_double(ds.dimrnd);
            // DIMDLE BD 46
            self.writer.write_bit_double(ds.dimdle);
            // DIMTP BD 47
            self.writer.write_bit_double(ds.dimtp);
            // DIMTM BD 48
            self.writer.write_bit_double(ds.dimtm);
        }

        // R2007+
        if self.version.r2007_plus() {
            // DIMFXL BD 49
            self.writer.write_bit_double(ds.dimfxl);
            // DIMJOGANG BD 50 — clamp to valid range [5°..90°]
            self.writer
                .write_bit_double(ds.dimjogang.clamp(0.0873, std::f64::consts::FRAC_PI_2));
            // DIMTFILL BS 69
            self.writer.write_bit_short(ds.dimtfill);
            // DIMTFILLCLR CMC 70
            self.writer.write_cm_color(&dimtfillclr_color);
        }

        // R2000+
        if self.version.r2000_plus() {
            // DIMTOL B 71
            self.writer.write_bit(ds.dimtol);
            // DIMLIM B 72
            self.writer.write_bit(ds.dimlim);
            // DIMTIH B 73
            self.writer.write_bit(ds.dimtih);
            // DIMTOH B 74
            self.writer.write_bit(ds.dimtoh);
            // DIMSE1 B 75
            self.writer.write_bit(ds.dimse1);
            // DIMSE2 B 76
            self.writer.write_bit(ds.dimse2);
            // DIMTAD BS 77
            self.writer.write_bit_short(ds.dimtad);
            // DIMZIN BS 78
            self.writer.write_bit_short(ds.dimzin);
            // DIMAZIN BS 79
            self.writer.write_bit_short(ds.dimazin);
        }

        // R2007+
        if self.version.r2007_plus() {
            // DIMARCSYM BS 90
            self.writer.write_bit_short(ds.dimarcsym);
        }

        // R2000+
        if self.version.r2000_plus() {
            // DIMTXT BD 140
            self.writer.write_bit_double(ds.dimtxt);
            // DIMCEN BD 141
            self.writer.write_bit_double(ds.dimcen);
            // DIMTSZ BD 142
            self.writer.write_bit_double(ds.dimtsz);
            // DIMALTF BD 143
            self.writer.write_bit_double(ds.dimaltf);
            // DIMLFAC BD 144
            self.writer.write_bit_double(ds.dimlfac);
            // DIMTVP BD 145
            self.writer.write_bit_double(ds.dimtvp);
            // DIMTFAC BD 146
            self.writer.write_bit_double(ds.dimtfac);
            // DIMGAP BD 147
            self.writer.write_bit_double(ds.dimgap);
            // DIMALTRND BD 148
            self.writer.write_bit_double(ds.dimaltrnd);
            // DIMALT B 170
            self.writer.write_bit(ds.dimalt);
            // DIMALTD BS 171
            self.writer.write_bit_short(ds.dimaltd);
            // DIMTOFL B 172
            self.writer.write_bit(ds.dimtofl);
            // DIMSAH B 173
            self.writer.write_bit(ds.dimsah);
            // DIMTIX B 174
            self.writer.write_bit(ds.dimtix);
            // DIMSOXD B 175
            self.writer.write_bit(ds.dimsoxd);
            // DIMCLRD BS 176
            self.writer.write_cm_color(&dimclrd_color);
            // DIMCLRE BS 177
            self.writer.write_cm_color(&dimclre_color);
            // DIMCLRT BS 178
            self.writer.write_cm_color(&dimclrt_color);
            // DIMADEC BS 179
            self.writer.write_bit_short(ds.dimadec);
            // DIMDEC BS 271
            self.writer.write_bit_short(ds.dimdec);
            // DIMTDEC BS 272
            self.writer.write_bit_short(ds.dimtdec);
            // DIMALTU BS 273
            self.writer.write_bit_short(ds.dimaltu);
            // DIMALTTD BS 274
            self.writer.write_bit_short(ds.dimalttd);
            // DIMAUNIT BS 275
            self.writer.write_bit_short(ds.dimaunit);
            // DIMFRAC BS 276
            self.writer.write_bit_short(ds.dimfrac);
            // DIMLUNIT BS 277
            self.writer.write_bit_short(ds.dimlunit);
            // DIMDSEP BS 278
            self.writer.write_bit_short(ds.dimdsep);
            // DIMTMOVE BS 279
            self.writer.write_bit_short(ds.dimtmove);
            // DIMJUST BS 280
            self.writer.write_bit_short(ds.dimjust);
            // DIMSD1 B 281
            self.writer.write_bit(ds.dimsd1);
            // DIMSD2 B 282
            self.writer.write_bit(ds.dimsd2);
            // DIMTOLJ BS 283
            self.writer.write_bit_short(ds.dimtolj);
            // DIMTZIN BS 284
            self.writer.write_bit_short(ds.dimtzin);
            // DIMALTZ BS 285
            self.writer.write_bit_short(ds.dimaltz);
            // DIMALTTZ BS 286
            self.writer.write_bit_short(ds.dimalttz);
            // DIMUPT B 288
            self.writer.write_bit(ds.dimupt);
            // DIMATFIT BS 289
            self.writer.write_bit_short(ds.dimatfit);
        }

        // R2007+
        if self.version.r2007_plus() {
            // DIMFXLON B 290
            self.writer.write_bit(ds.dimfxlon);
        }

        // R2010+
        if self.version.r2010_plus() {
            // DIMTXTDIRECTION B 295
            self.writer.write_bit(ds.dimtxtdirection);
            // DIMALTMZF BD
            self.writer.write_bit_double(ds.dimaltmzf);
            // DIMALTMZS T
            self.writer.write_variable_text(&ds.dimaltmzs);
            // DIMMZF BD
            self.writer.write_bit_double(ds.dimmzf);
            // DIMMZS T
            self.writer.write_variable_text(&ds.dimmzs);
        }

        // R2000+
        if self.version.r2000_plus() {
            // DIMLWD BS 371
            self.writer.write_bit_short(ds.dimlwd);
            // DIMLWE BS 372
            self.writer.write_bit_short(ds.dimlwe);
        }

        // Common: Unknown B 70
        self.writer.write_bit(false);

        // ── Handle references ───────────────────────────────────────

        // External reference block handle (hard pointer)
        self.writer
            .write_handle(DwgReferenceType::HardPointer, ds.xref_handle.value());

        // 340 DIMTXSTY (hard pointer)
        self.writer
            .write_handle(DwgReferenceType::HardPointer, ds.dimtxsty_handle.value());

        // R2000+
        if self.version.r2000_plus() {
            // 341 DIMLDRBLK (hard pointer)
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ds.dimldrblk.value());
            // 342 DIMBLK (hard pointer)
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ds.dimblk.value());
            // 343 DIMBLK1 (hard pointer)
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ds.dimblk1.value());
            // 344 DIMBLK2 (hard pointer)
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ds.dimblk2.value());
        }

        // R2007+
        if self.version.r2007_plus() {
            // 345 dimltype (hard pointer)
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ds.dimltex_handle.value());
            // 346 dimltex1 (hard pointer)
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ds.dimltex1_handle.value());
            // 347 dimltex2 (hard pointer)
            self.writer
                .write_handle(DwgReferenceType::HardPointer, ds.dimltex2_handle.value());
        }

        self.register_object(ds.handle);
    }

    // ── Block entity writing ────────────────────────────────────────

    /// Write block begin/entities/end for every block record.
    fn write_block_entities(&mut self) {
        use crate::io::dwg::parallel::{map_chunks, worker_count};

        let block_records: Vec<BlockRecord> = self
            .document
            .block_records
            .iter().cloned()
            .collect();

        for br in &block_records {
            // An xref block record references an external drawing: its contents
            // live in that file, not here. Some hosts merge the resolved xref
            // geometry into the block record for display; serializing those as
            // owned entities would bind/explode the xref into the host file on
            // the next open. Write the header with an empty owned list and skip
            // the entity loop entirely, leaving only the BLOCK/ENDBLK markers.
            // This matches the reader, which writes/reads no owned-object count
            // for an xref block (see the `is_xref` guards in the header).
            let is_xref = br.flags.is_xref || br.flags.is_xref_overlay;

            // Keep only live entities directly owned by the block header.
            let live_handles: Vec<Handle> = br
                .entity_handles
                .iter()
                .copied()
                .filter(|h| self.document.entity_index.contains_key(h))
                .collect();
            let entity_handles_for_header = if is_xref {
                Vec::new()
            } else {
                // Preserve the original order when it still matches the live set.
                match self.document.block_entity_handles.get(&br.handle) {
                    Some(orig) => {
                        let valid: HashSet<u64> = live_handles.iter().map(|h| h.value()).collect();
                        let filtered: Vec<Handle> = orig
                            .iter()
                            .copied()
                            .filter(|h| valid.contains(&h.value()))
                            .collect();
                        if filtered.len() == live_handles.len() {
                            filtered
                        } else {
                            live_handles.clone()
                        }
                    }
                    None => live_handles.clone(),
                }
            };
            self.write_block_header_with_handles(br, &entity_handles_for_header);
            self.write_block_begin(br);

            if !is_xref {
                // Look up entities by handle from the document. Iterate the
                // dangling-filtered list so the pre-R2004 prev/next links
                // never point at a handle that is not in the stream.
                let handles = &live_handles;
                let len = handles.len();
                let parallel = self.version.r2004_plus() && handles.len() >= 1_024;
                let mut i = 0usize;
                while i < len {
                    if parallel
                        && self
                            .document
                            .entity_index
                            .get(&handles[i])
                            .is_some_and(|idx| {
                                Self::parallel_entity_safe(self.document.entities[*idx].as_ref())
                            })
                    {
                        let start = i;
                        i += 1;
                        while i < len
                            && self
                                .document
                                .entity_index
                                .get(&handles[i])
                                .is_some_and(|idx| {
                                    Self::parallel_entity_safe(
                                        self.document.entities[*idx].as_ref(),
                                    )
                                })
                        {
                            i += 1;
                        }
                        let run = &handles[start..i];
                        let mut unique = foldhash::HashSet::default();
                        let safe_to_batch = run.len() >= 1_024
                            && run.iter().all(|handle| {
                                !self.registered_handles.contains(&handle.value())
                                    && unique.insert(handle.value())
                            });
                        if safe_to_batch {
                            let worker_count = worker_count();
                            let chunk_size =
                                run.len().div_ceil(worker_count * 4).max(512);
                            let batches: Vec<ParallelEntityBatch> =
                                map_chunks(run, chunk_size, |chunk| {
                                    self.serialize_parallel_entity_batch(chunk, br.handle)
                                });
                            for batch in batches {
                                self.append_parallel_entity_batch(batch);
                            }
                            continue;
                        }
                        for (offset, eh) in run.iter().enumerate() {
                            if let Some(&idx) = self.document.entity_index.get(eh) {
                                self.prev_handle =
                                    (start + offset > 0).then(|| handles[start + offset - 1]);
                                self.next_handle =
                                    (start + offset + 1 < len).then(|| handles[start + offset + 1]);
                                self.write_listed_entity(&self.document.entities[idx], br.handle);
                            }
                        }
                        continue;
                    }

                    let eh = &handles[i];
                    if let Some(&idx) = self.document.entity_index.get(eh) {
                        let entity = &self.document.entities[idx];
                        // Set prev/next for entity linking (pre-R2004)
                        self.prev_handle = (i > 0).then(|| handles[i - 1]);
                        self.next_handle = (i + 1 < len).then(|| handles[i + 1]);

                        self.write_listed_entity(entity, br.handle);
                    }
                    i += 1;
                }
            }

            self.prev_handle = None;
            self.next_handle = None;

            self.write_block_end(br);
        }
    }

    /// Write an entity of `record`'s entity list with the record as its
    /// owner, as the BLOCK/ENDBLK markers are and as the DXF writer writes
    /// group 330. The entity mode follows the owner handle, so an owner that
    /// names another record (a DXF 330 of `*Model_Space` on an entity of a
    /// named block) would write the entity in that space while this record
    /// lists it, and readers that go by the mode would drop it from the block.
    fn write_listed_entity(&mut self, entity: &EntityType, record: Handle) {
        if entity.common().owner_handle == record {
            self.write_entity(entity);
            return;
        }
        let mut entity = entity.clone();
        let common = entity.common_mut();
        common.owner_handle = record;
        // The verbatim record still holds the old owner.
        common.raw_record = None;
        self.write_entity(&entity);
    }

    /// Write back the entities the reader kept with a dangling owner (#133):
    /// records whose owner handle names no block record, entity or object,
    /// such as the picture of an erased anonymous dimension block. No block
    /// lists them, so `write_block_entities` never reaches them; they are
    /// written here unchanged, still naming their original owner, so a
    /// round-trip keeps them without making them members of a drawable block.
    /// R2004+ definitions can also have unlisted records with a valid
    /// owner. Keep those records outside the header on modern rewrites.
    fn write_retained_orphans(&mut self) {
        let excluded_owners: foldhash::HashSet<Handle> = self
            .document
            .block_records
            .iter()
            .filter(|record| {
                !(self.version.r2004_plus()
                    && crate::io::dwg::explicit_definition(self.document.dwg_source_version, record)
                    && self.document.block_entity_handles.contains_key(&record.handle))
            })
            .map(|record| record.handle)
            .collect();
        let written: foldhash::HashSet<u64> =
            self.handle_map.iter().map(|(handle, _)| *handle).collect();
        let orphans: Vec<usize> = self
            .document
            .entities
            .iter()
            .enumerate()
            .filter(|(_, entity)| {
                let common = entity.common();
                let owner = common.owner_handle;
                !matches!(
                    entity.as_ref(),
                    EntityType::AttributeEntity(_) | EntityType::Block(_) | EntityType::BlockEnd(_)
                ) && !owner.is_null()
                    && !excluded_owners.contains(&owner)
                    && !self.document.entity_index.contains_key(&owner)
                    && !self.document.objects.contains_key(&owner)
                    && !written.contains(&common.handle.value())
            })
            .map(|(index, _)| index)
            .collect();
        self.prev_handle = None;
        self.next_handle = None;
        for index in orphans {
            self.write_entity(&self.document.entities[index]);
        }
    }

    fn parallel_entity_safe(entity: &EntityType) -> bool {
        !matches!(
            entity,
            EntityType::Insert(_)
                | EntityType::Polyline2D(_)
                | EntityType::Polyline3D(_)
                | EntityType::PolyfaceMesh(_)
                | EntityType::PolygonMesh(_)
                | EntityType::Polyline(_)
                | EntityType::Solid3D(_)
                | EntityType::Region(_)
                | EntityType::Body(_)
                | EntityType::Surface(_)
                | EntityType::Block(_)
                | EntityType::BlockEnd(_)
        )
    }

    fn serialize_parallel_entity_batch(
        &self,
        handles: &[Handle],
        record: Handle,
    ) -> ParallelEntityBatch {
        let encoding = crate::io::dxf::code_page::encoding_from_dwg_code_page(
            crate::io::dxf::code_page::dwg_code_page_index(&self.document.header.code_page),
        );
        let mut worker = Self {
            version: self.version,
            dxf_version: self.dxf_version,
            paper_space_block_handle: self.paper_space_block_handle,
            document: self.document,
            writer: DwgMergedWriter::with_encoding(self.version, self.dxf_version, encoding),
            output: Vec::with_capacity(handles.len().saturating_mul(64)),
            handle_map: Vec::with_capacity(handles.len()),
            object_queue: VecDeque::new(),
            prev_handle: None,
            next_handle: None,
            next_alloc_handle: self.next_alloc_handle,
            model_space_extents: None,
            sab_entries: Vec::new(),
            pending_has_ds_data: false,
            pending_stored_header: None,
            visited_objects: HashSet::new(),
            class_instance_counts: HashMap::new(),
            pending_type_code: None,
            class_counts_complete: true,
            registered_handles: HashSet::with_capacity(handles.len()),
            raw_excluded_handles: std::sync::Arc::clone(&self.raw_excluded_handles),
            xdic_owner_index: std::sync::Arc::clone(&self.xdic_owner_index),
            block_users: std::sync::Arc::clone(&self.block_users),
            entity_modes: std::sync::Arc::clone(&self.entity_modes),
            live_handles: std::sync::Arc::clone(&self.live_handles),
            block_ordinals: std::sync::Arc::clone(&self.block_ordinals),
            owner_overrides: HashMap::new(),
            linetype_handles: HashMap::new(),
            entity_layer_handles: foldhash::HashMap::default(),
        };
        for handle in handles {
            if let Some(&idx) = worker.document.entity_index.get(handle) {
                worker.write_listed_entity(&worker.document.entities[idx], record);
            }
        }
        ParallelEntityBatch {
            output: worker.output,
            handle_map: worker.handle_map,
            object_queue: worker.object_queue,
            registered_handles: worker.registered_handles,
            class_instance_counts: worker.class_instance_counts,
            class_counts_complete: worker.class_counts_complete,
        }
    }

    fn append_parallel_entity_batch(&mut self, batch: ParallelEntityBatch) {
        debug_assert!(
            batch
                .registered_handles
                .iter()
                .all(|handle| !self.registered_handles.contains(handle)),
            "parallel entity batch emitted a duplicate handle"
        );
        let base = self.output.len() as u32;
        self.output.extend_from_slice(&batch.output);
        self.handle_map.extend(
            batch
                .handle_map
                .into_iter()
                .map(|(handle, offset)| (handle, base + offset)),
        );
        self.object_queue.extend(batch.object_queue);
        self.registered_handles.extend(batch.registered_handles);
        #[expect(clippy::iter_over_hash_type, reason = "each class has its own sum")]
        for (class_number, count) in batch.class_instance_counts {
            *self.class_instance_counts.entry(class_number).or_default() += count;
        }
        self.class_counts_complete &= batch.class_counts_complete;
    }

    /// Write a BLOCK_HEADER (block record) object with explicit entity handles.
    fn write_block_header_with_handles(&mut self, record: &BlockRecord, entity_handles: &[Handle]) {
        // Before R2007 the block record has no insertion-units field; the
        // units travel in the ACAD `DesignCenter Data` EED (version 1).
        let had_units = self
            .existing_xdata_values(record.handle, "ACAD")
            .is_some_and(|values| {
                values.iter().any(|value| {
                    matches!(value, crate::xdata::XDataValue::String(label) if label == "DesignCenter Data")
                })
            });
        let extra = if self.version.r2007_plus() || (record.units == 0 && !had_units) {
            Vec::new()
        } else {
            let mut units = crate::xdata::ExtendedDataRecord::new("ACAD");
            units.values = crate::tables::block_record::design_center_units_values(record.units);
            self.encode_xdata_record(&units).into_iter().collect()
        };
        self.write_common_non_entity_data_eed(
            common::OBJ_BLOCK_HEADER,
            record.handle,
            self.document.block_records.handle(),
            &[],
            &None,
            extra,
        );

        // Paper-space headers store the bare name; BLOCK markers keep the
        // layout suffix so readers can recover distinct block-record names.
        let dwg_name = if record.is_paper_space() {
            "*Paper_Space"
        } else {
            dwg_block_name(self.document, record, self.paper_space_block_handle)
        };
        self.writer.write_variable_text(dwg_name);
        // Xref dependant
        self.write_xref_dependant_bit();

        // Anonymous flag
        self.writer.write_bit(record.flags.anonymous);
        // Has attributes: never on a layout block record, as AutoCAD writes it
        // (ZWCAD's AUDIT flags a layout with the bit set).
        // A layout handle counts only when it resolves: an orphaned block can
        // keep a dangling one, and its ATTDEFs still need the bit.
        let is_layout = record.is_model_space()
            || record.is_paper_space()
            || matches!(
                self.document.objects.get(&record.layout),
                Some(ObjectType::Layout(_))
            );
        let has_attributes = !is_layout
            && record.entity_handles.iter().any(|handle| {
                matches!(
                    self.document.get_entity(*handle),
                    Some(EntityType::AttributeDefinition(_))
                )
            });
        self.writer
            .write_bit(!is_layout && (record.flags.has_attributes || has_attributes));
        // Is xref
        self.writer.write_bit(record.flags.is_xref);
        // Is xref overlay
        self.writer.write_bit(record.flags.is_xref_overlay);

        // R2000+: "loaded" bit, 1 = xref currently unloaded (0 = loaded)
        if self.version.r2000_plus() {
            self.writer.write_bit(record.flags.is_xref_unloaded);
        }

        // R2004+: owned object count (non-xref)
        if self.version.r2004_plus() && !record.flags.is_xref && !record.flags.is_xref_overlay {
            self.writer.write_bit_long(entity_handles.len() as i32);
        }

        // Base point (from Block entity if found)
        let base_pt = record
            .entity_handles
            .iter()
            .find_map(|eh| {
                if let Some(EntityType::Block(b)) = self
                    .document
                    .entity_index
                    .get(eh)
                    .map(|&idx| self.document.entities[idx].as_ref())
                {
                    Some(b.base_point)
                } else {
                    None
                }
            })
            .unwrap_or(record.base_point);
        self.writer.write_3bit_double(base_pt);

        // Xref path
        self.writer.write_variable_text(&record.xref_path);

        // R2000+: insert count bytes + block description + preview data
        if self.version.r2000_plus() {
            // Insert count bytes: one non-zero byte per insert handle written
            // below, then a zero terminator.
            for (i, _) in self.block_insert_handles(record).iter().enumerate() {
                let b = record
                    .insert_count_bytes
                    .get(i)
                    .copied()
                    .filter(|b| *b != 0)
                    .unwrap_or(1);
                self.writer.write_byte(b);
            }
            self.writer.write_byte(0);

            // Block description
            self.writer.write_variable_text(&record.description);

            // Preview data
            self.writer.write_bit_long(record.preview_data.len() as i32);
            for &b in &record.preview_data {
                self.writer.write_byte(b);
            }
        }

        // R2007+: units, explodable, scaling
        if self.version.r2007_plus() {
            self.writer.write_bit_short(record.units);
            self.writer.write_bit(record.explodable);
            self.writer
                .write_byte(if record.scale_uniformly { 1 } else { 0 });
        }

        // NULL handle (hard pointer)
        self.writer.write_handle(DwgReferenceType::HardPointer, 0);

        // BLOCK entity handle (hard owner)
        self.writer.write_handle(
            DwgReferenceType::HardOwnership,
            record.block_entity_handle.value(),
        );

        // R13-R2000: first/last entity handles
        if self.version.r13_15_only() && !record.flags.is_xref && !record.flags.is_xref_overlay {
            let first = entity_handles.first().copied().unwrap_or(Handle::NULL);
            let last = entity_handles.last().copied().unwrap_or(Handle::NULL);
            self.writer
                .write_handle(DwgReferenceType::SoftPointer, first.value());
            self.writer
                .write_handle(DwgReferenceType::SoftPointer, last.value());
        }

        // R2004+: entity handles (hard owner). Xref blocks own no entities in
        // the format — the owned-object count is skipped above, so the reader
        // reads zero handles here. Writing any would desync the handle stream
        // and corrupt the block record on read, matching the R13-R2000 guard.
        if self.version.r2004_plus() && !record.flags.is_xref && !record.flags.is_xref_overlay {
            for h in entity_handles {
                self.writer
                    .write_handle(DwgReferenceType::HardOwnership, h.value());
            }
        }

        // ENDBLK handle (hard owner)
        self.writer.write_handle(
            DwgReferenceType::HardOwnership,
            record.block_end_handle.value(),
        );

        // R2000+: insert handles come BEFORE the layout handle (ODA spec
        // order: endblk, inserts[num_inserts], layout). Writing layout first
        // desyncs the handle stream for any block that is referenced by an
        // insert, making ACAD discard the block record (eWrongObjectType).
        if self.version.r2000_plus() {
            for ih in self.block_insert_handles(record) {
                self.writer
                    .write_handle(DwgReferenceType::SoftPointer, ih.value());
            }
        }

        // R2000+: layout handle
        if self.version.r2000_plus() {
            self.writer
                .write_handle(DwgReferenceType::HardPointer, record.layout.value());
        }

        self.register_object(record.handle);
    }

    /// Write BLOCK entity (block begin).
    fn write_block_begin(&mut self, record: &BlockRecord) {
        // New documents reserve marker handles in BlockRecord without storing
        // BLOCK entities. Synthesize those markers; imported ones retain metadata.
        let block = if !record.block_entity_handle.is_null() {
            self.document
                .entity_index
                .get(&record.block_entity_handle)
                .and_then(|&idx| {
                    if let EntityType::Block(b) = self.document.entities[idx].as_ref() {
                        Some(b.clone())
                    } else {
                        None
                    }
                })
        } else {
            None
        };

        let handle = if let Some(ref b) = block {
            b.common.handle
        } else {
            record.block_entity_handle
        };

        let mut common = block
            .as_ref()
            .map(|b| &b.common)
            .cloned()
            .unwrap_or_else(|| EntityCommon {
                handle,
                owner_handle: record.handle,
                ..Default::default()
            });
        // The block record is the structural owner even when a damaged or
        // loosely decoded BLOCK marker carried a different common owner.
        common.owner_handle = record.handle;

        self.write_common_entity_data(
            common::OBJ_BLOCK,
            common.handle,
            common.owner_handle,
            &common.layer,
            &common.color,
            &common.line_weight,
            &common.transparency,
            common.invisible,
            common.linetype_scale,
            &common.linetype,
            &common.linetype_handle,
            &common.extended_data,
            &common.reactors,
            &common.xdictionary_handle,
            common.graphic_data.as_deref(),
            common.entity_mode,
            common.material_flags,
            &common.material_handle,
            common.shadow_flags,
            common.plotstyle_flags,
            &common.plotstyle_handle,
            &common.color_book_handle,
            &common.full_visual_style_handle,
            &common.face_visual_style_handle,
            &common.edge_visual_style_handle,
        );

        // An anonymous header stores the bare name (`*U`); its marker keeps the
        // number (`*U2`), as AutoCAD writes them, so readers that name a
        // definition after its marker can tell the definitions apart. The
        // number is the definition's place in BLOCK_CONTROL, which readers
        // count again: a definition removed before it moves it down.
        let stored = dwg_block_name(self.document, record, self.paper_space_block_handle);
        let marker_name = match self.block_ordinals.get(&record.handle) {
            Some(ordinal) if stored != record.name && stored.len() == 2 => {
                std::borrow::Cow::Owned(format!("{stored}{ordinal}"))
            }
            _ if record.flags.anonymous && record.name.starts_with('*') => {
                std::borrow::Cow::Borrowed(record.name.as_str())
            }
            _ => std::borrow::Cow::Borrowed(stored),
        };
        self.writer.write_variable_text(&marker_name);

        self.register_object(common.handle);
    }

    /// Write ENDBLK entity (block end).
    fn write_block_end(&mut self, record: &BlockRecord) {
        let block_end = if !record.block_end_handle.is_null() {
            self.document
                .entity_index
                .get(&record.block_end_handle)
                .and_then(|&idx| {
                    if let EntityType::BlockEnd(be) = self.document.entities[idx].as_ref() {
                        Some(be.clone())
                    } else {
                        None
                    }
                })
        } else {
            None
        };

        let mut common = block_end
            .map(|be| be.common)
            .unwrap_or_else(|| EntityCommon {
                handle: record.block_end_handle,
                owner_handle: record.handle,
                ..Default::default()
            });
        common.owner_handle = record.handle;

        self.write_common_entity_data(
            common::OBJ_ENDBLK,
            common.handle,
            common.owner_handle,
            &common.layer,
            &common.color,
            &common.line_weight,
            &common.transparency,
            common.invisible,
            common.linetype_scale,
            &common.linetype,
            &common.linetype_handle,
            &common.extended_data,
            &common.reactors,
            &common.xdictionary_handle,
            common.graphic_data.as_deref(),
            common.entity_mode,
            common.material_flags,
            &common.material_handle,
            common.shadow_flags,
            common.plotstyle_flags,
            &common.plotstyle_handle,
            &common.color_book_handle,
            &common.full_visual_style_handle,
            &common.face_visual_style_handle,
            &common.edge_visual_style_handle,
        );

        self.register_object(common.handle);
    }

    // ── Object queue draining ───────────────────────────────────────

    /// Debug bisection aid. When `ACADRUST_RAW_ALL` is set, every record the
    /// reader captured from the source file (see `CadDocument::raw_records`)
    /// is registered verbatim up front, so the normal serialisers are only
    /// used for record types listed in `ACADRUST_RAW_EXCLUDE` (comma-separated
    /// numeric DWG type codes or class DXF names, case-insensitive). The
    /// duplicate-handle guards in `register_object` / `register_raw_object`
    /// and the early return in `write_entity` keep the normal path from
    /// emitting a second copy. Compound parents and children are excluded
    /// together because their serializers also write their child records.
    /// Only meaningful for an unmodified document written back to its own version.
    fn preregister_raw_records(&mut self) {
        if std::env::var_os("ACADRUST_RAW_ALL").is_none() || self.document.raw_records.is_empty() {
            return;
        }
        let exclude: Vec<String> = std::env::var("ACADRUST_RAW_EXCLUDE")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        let mut handles: Vec<u64> = self.document.raw_records.keys().copied().collect();
        handles.sort_unstable();
        let mut excluded_handles = HashSet::new();
        for &h in &handles {
            let (type_code, raw) = &self.document.raw_records[&h];
            if raw.version != self.dxf_version {
                continue;
            }
            let class_name = if *type_code >= 500 {
                self.document
                    .classes
                    .iter()
                    .find(|c| c.class_number == *type_code)
                    .map(|c| c.dxf_name.to_ascii_uppercase())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let code_str = type_code.to_string();
            // Category tokens: TABLES (symbol tables + controls + block headers),
            // ENTITIES, OBJECTS (everything else).
            let is_table = crate::io::dwg::dwg_stream_readers::object_reader::common::is_table_type(
                *type_code,
            );
            let is_entity = if *type_code >= 500 {
                self.document
                    .classes
                    .iter()
                    .find(|c| c.class_number == *type_code)
                    .map(|c| c.is_an_entity)
                    .unwrap_or(false)
            } else {
                crate::io::dwg::dwg_stream_readers::object_reader::common::is_entity_type(
                    *type_code,
                )
            };
            let category = if is_table {
                "TABLES"
            } else if is_entity {
                "ENTITIES"
            } else {
                "OBJECTS"
            };
            if exclude.iter().any(|e| {
                *e == code_str || *e == category || (!class_name.is_empty() && *e == class_name)
            }) {
                excluded_handles.insert(h);
            }
        }

        // Child records are folded into their parent on read. Selecting any
        // member must run the parent writer and replace the whole child set.
        #[expect(clippy::iter_over_hash_type, reason = "an owner is never a child, so this only fills a set")]
        for (&child, &owner) in &self.document.raw_record_owners {
            if excluded_handles.contains(&child) {
                excluded_handles.insert(owner);
            }
        }
        #[expect(clippy::iter_over_hash_type, reason = "an owner is never a child, so this only fills a set")]
        for (&child, &owner) in &self.document.raw_record_owners {
            if excluded_handles.contains(&owner) {
                excluded_handles.insert(child);
            }
        }
        self.raw_excluded_handles = std::sync::Arc::new(excluded_handles);

        let (mut registered, mut excluded, mut skipped) = (0usize, 0usize, 0usize);
        for h in handles {
            let (_, raw) = &self.document.raw_records[&h];
            if raw.version != self.dxf_version {
                skipped += 1;
                continue;
            }
            if self.raw_excluded_handles.contains(&h) {
                excluded += 1;
                continue;
            }
            self.register_raw_object(Handle::from(h), &raw.data, raw.handle_bits);
            if let Some(entity) = self.document.get_entity(Handle::from(h)) {
                self.queue_raw_entity_sab(entity);
            }
            registered += 1;
        }
        diagnostic!(
            "[acadrust raw-all] registered={registered} excluded={excluded} version-skipped={skipped} exclude={exclude:?}"
        );
    }

    /// Drain the object queue, writing each non-graphical object.
    fn write_objects(&mut self) {
        // Phase 1: drain the queue (root dict entries + xdict handles)
        while let Some(handle) = self.object_queue.pop_front() {
            if self.visited_objects.contains(&handle) {
                continue;
            }
            if let Some(obj) = self.document.objects.get(&handle) {
                self.visited_objects.insert(handle);
                let obj = obj.clone();
                self.write_object(&obj);
            }
        }

        // Phase 2: write any remaining objects not yet visited.
        // Extension dictionaries on table entries (layers, block records,
        // etc.) may not be reachable from the root dictionary chain because
        // the table entry structs don't store xdictionary handles.  This
        // loop catches all orphaned dictionaries, XRecords, etc.
        //
        // First, seed visited_objects with ALL handles already written
        // (table controls, table entries, block entities, Phase 1 objects)
        // to prevent Phase 2 from creating duplicate handle→offset entries
        // that would corrupt the Object Map.
        for &(handle_val, _) in &self.handle_map {
            self.visited_objects.insert(Handle::from(handle_val));
        }

        let mut remaining: Vec<(Handle, ObjectType)> = self
            .document
            .objects
            .iter()
            .filter(|(h, _)| !self.visited_objects.contains(h))
            .map(|(h, o)| (*h, o.clone()))
            .collect();
        // `objects` is a HashMap: iterate in handle order so the same
        // document writes the same bytes on every call.
        remaining.sort_by_key(|(h, _)| h.value());

        for (handle, obj) in remaining {
            self.visited_objects.insert(handle);
            self.write_object(&obj);
            // Drain any newly enqueued objects (children of orphan dicts)
            while let Some(child) = self.object_queue.pop_front() {
                if self.visited_objects.contains(&child) {
                    continue;
                }
                if let Some(child_obj) = self.document.objects.get(&child) {
                    self.visited_objects.insert(child);
                    let child_obj = child_obj.clone();
                    self.write_object(&child_obj);
                }
            }
        }
    }

    // ── Access helpers ──────────────────────────────────────────────

    /// Get the output bytes.
    pub fn output(&self) -> &[u8] {
        &self.output
    }

    /// Get the handle map.
    pub fn handle_map(&self) -> &[(u64, u32)] {
        &self.handle_map
    }
}

// ── Tests ──────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::Line;
    use crate::objects::Dictionary;

    #[test]
    fn object_writer_allocates_above_an_existing_polyface_end() {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let owner = doc
            .add_entity(EntityType::PolyfaceMesh(Box::default()))
            .unwrap();
        let marker = Handle::new(doc.next_handle());
        let Some(EntityType::PolyfaceMesh(mesh)) = doc.get_entity_mut(owner) else {
            panic!("missing polyface mesh");
        };
        mesh.seqend_handle = Some(marker);

        let mut writer = DwgObjectWriter::new(&doc).unwrap();
        let fresh = writer.alloc_handle();
        assert!(
            fresh > marker,
            "object writer allocated {fresh} over marker {marker}"
        );
    }

    #[test]
    fn object_writer_creates_for_default_document() {
        let doc = CadDocument::new();
        let writer = DwgObjectWriter::new(&doc);
        writer.unwrap();
    }

    #[test]
    fn object_writer_writes_basic_document() {
        let doc = CadDocument::new();
        let writer = DwgObjectWriter::new(&doc).unwrap();
        let (output, handle_map, _, _) = writer.write();
        // Should have produced some output (at least the 0x0DCA marker)
        assert!(!output.is_empty());
        // Should have recorded some handles (table controls + entries)
        assert!(!handle_map.is_empty());
    }

    #[test]
    fn object_writer_encodes_dca_marker() {
        let doc = CadDocument::new();
        let writer = DwgObjectWriter::new(&doc).unwrap();
        let (output, _, _, _) = writer.write();
        // First 4 bytes should be 0x0DCA as little-endian i32
        if output.len() >= 4 {
            let marker = i32::from_le_bytes([output[0], output[1], output[2], output[3]]);
            assert_eq!(marker, 0x0DCA);
        }
    }

    #[test]
    fn extension_dictionary_index_matches_document_fallback() {
        let mut document = CadDocument::new();
        let owner = document
            .add_entity(EntityType::Line(Line::from_coords(
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0,
            )))
            .expect("line");
        let dictionary_handle = document.allocate_handle();
        let dictionary = Dictionary {
            handle: dictionary_handle,
            owner,
            ..Dictionary::new()
        };
        document
            .objects
            .insert(dictionary_handle, ObjectType::Dictionary(dictionary));

        let expected = document.extension_dictionary_handle(owner);
        let writer = DwgObjectWriter::new(&document).expect("writer");
        assert_eq!(writer.extension_dictionary_handle(owner), expected);
    }
}

/// Objects of a class the output does not register. A save to an older
/// version leaves them out (they would be written under the fallback type
/// code 500). A save back to the version the drawing was read from has no
/// such problem to solve, so the object stays.
#[cfg(test)]
mod unregistered_class_tests {
    use super::*;
    use crate::objects::{AssociativeObject, DataObject, DataObjectData};

    fn data_object_handles(version: DxfVersion, source: Option<DxfVersion>) -> Vec<u64> {
        let mut doc = CadDocument::with_version(version);
        doc.dwg_source_version = source;
        let handle = Handle::new(0x7000);
        let mut object = DataObject::new(DataObjectData::BreakPointRef);
        object.handle = handle;
        doc.objects.insert(handle, ObjectType::DataObject(object));
        doc.classes.clear();
        assert!(doc.classes.get_by_name("BREAKPOINTREF").is_none());
        let (_, handles, _, _) = DwgObjectWriter::new(&doc).unwrap().write();
        handles.into_iter().map(|(h, _)| h).collect()
    }

    fn associative_handles(version: DxfVersion, source: Option<DxfVersion>) -> Vec<u64> {
        let mut doc = CadDocument::with_version(version);
        doc.dwg_source_version = source;
        let handle = Handle::new(0x7100);
        let mut object =
            AssociativeObject::new("ACDBASSOCPERSSUBENTMANAGER", "AcDbAssocPersSubentManager");
        object.handle = handle;
        doc.objects.insert(handle, ObjectType::Associative(object));
        doc.classes.clear();
        let (_, handles, _, _) = DwgObjectWriter::new(&doc).unwrap().write();
        handles.into_iter().map(|(h, _)| h).collect()
    }

    #[test]
    fn an_object_with_no_registered_class_is_left_out_of_an_older_save() {
        for version in [DxfVersion::AC1014, DxfVersion::AC1015, DxfVersion::AC1018] {
            assert!(
                !data_object_handles(version, None).contains(&0x7000),
                "{version:?}: an object of an unregistered class was written (as type 500)"
            );
        }
    }

    #[test]
    fn an_object_with_no_registered_class_is_left_out_when_the_source_is_another_version() {
        assert!(
            !data_object_handles(DxfVersion::AC1015, Some(DxfVersion::AC1018)).contains(&0x7000)
        );
    }

    #[test]
    fn an_associative_object_with_no_registered_class_is_left_out_of_an_older_save() {
        for version in [DxfVersion::AC1014, DxfVersion::AC1015, DxfVersion::AC1018] {
            assert!(
                !associative_handles(version, None).contains(&0x7100),
                "{version:?}: an associative object of an unregistered class was written as type 500"
            );
        }
    }

    #[test]
    fn a_same_version_save_keeps_it() {
        assert!(
            data_object_handles(DxfVersion::AC1015, Some(DxfVersion::AC1015)).contains(&0x7000)
        );
    }

    #[test]
    fn a_same_version_save_keeps_an_associative_object() {
        assert!(
            associative_handles(DxfVersion::AC1018, Some(DxfVersion::AC1018)).contains(&0x7100)
        );
    }
}

/// Records of a registered class with semantic properties (#319, a custom class
/// read from DXF) are written as proxies. The proxy's class number must name
/// the record's class in the table: 498 and 499 are the proxy type codes, not
/// classes, and ODA refuses such a proxy ("No ClassId") and recovers the whole
/// file.
#[cfg(test)]
mod registered_class_proxy_tests {
    use super::*;
    use crate::classes::DxfClass;
    use crate::entities::{ExtendedEntity, ExtendedEntityData, RegisteredClassEntityData};
    use crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
    use crate::objects::{RegisteredClassObject, SemanticProperty, SemanticPropertyValue};

    const ENTITY_CLASS: (&str, &str) = ("SPDSNOTE", "mcsDbObjectNote");
    const OBJECT_CLASS: (&str, &str) = ("SPDSDATACONTAINER", "mcsDbDataContainer");
    const OBJECT: Handle = Handle::new(0x7300);

    fn properties() -> Vec<SemanticProperty> {
        vec![SemanticProperty {
            subclass: ENTITY_CLASS.1.to_string(),
            code: 1,
            value: SemanticPropertyValue::Text("Note".to_string()),
        }]
    }

    /// A drawing with one registered-class entity and one registered-class
    /// object, both with properties, and their classes in the table.
    fn document(version: DxfVersion) -> (CadDocument, Handle) {
        let mut doc = CadDocument::with_version(version);
        doc.classes
            .add_or_update(DxfClass::new_entity(ENTITY_CLASS.0, ENTITY_CLASS.1));
        doc.classes
            .add_or_update(DxfClass::new(OBJECT_CLASS.0, OBJECT_CLASS.1));
        let entity = doc
            .add_entity(EntityType::Extended(Box::new(ExtendedEntity {
                common: Default::default(),
                data: ExtendedEntityData::RegisteredClass(RegisteredClassEntityData {
                    dxf_name: ENTITY_CLASS.0.to_string(),
                    cpp_class_name: ENTITY_CLASS.1.to_string(),
                    properties: properties(),
                    ..Default::default()
                }),
            })))
            .unwrap();
        doc.objects.insert(
            OBJECT,
            ObjectType::RegisteredClass(Box::new(RegisteredClassObject {
                handle: OBJECT,
                owner: doc.header.named_objects_dict_handle,
                dxf_name: OBJECT_CLASS.0.to_string(),
                cpp_class_name: OBJECT_CLASS.1.to_string(),
                properties: properties(),
                ..Default::default()
            })),
        );
        (doc, entity)
    }

    fn class_number(doc: &CadDocument, name: &str) -> i32 {
        i32::from(doc.classes.get_by_name(name).unwrap().class_number)
    }

    /// Type code and class number of the proxy records written for `entity`
    /// and [`OBJECT`].
    fn written_proxies(doc: &CadDocument, entity: Handle) -> [(i16, i32); 2] {
        let (output, handles, _, _) = DwgObjectWriter::new(doc).unwrap().write();
        let offsets: HashMap<u64, i64> = handles
            .iter()
            .map(|(handle, offset)| (*handle, i64::from(*offset)))
            .collect();
        let reader = DwgObjectReader::new(output, doc.version, offsets.clone()).unwrap();
        let record = |handle: Handle| {
            let offset = usize::try_from(offsets[&handle.value()]).unwrap();
            reader.read_record_at(offset).unwrap()
        };
        let (entity_type, mut merged) = record(entity);
        reader.read_common_entity_data(&mut merged, entity_type);
        let entity_class = merged.read_bit_long();
        let (object_type, mut merged) = record(OBJECT);
        reader.read_common_non_entity_data(&mut merged, object_type);
        let object_class = merged.read_bit_long();
        [(entity_type, entity_class), (object_type, object_class)]
    }

    #[test]
    fn proxies_of_registered_classes_name_their_class() {
        for version in [
            DxfVersion::AC1015,
            DxfVersion::AC1018,
            DxfVersion::AC1024,
            DxfVersion::AC1032,
        ] {
            let (doc, entity) = document(version);
            let [(entity_type, entity_class), (object_type, object_class)] =
                written_proxies(&doc, entity);
            assert_eq!(entity_type, common::OBJ_PROXY_ENTITY, "{version:?}");
            assert_eq!(object_type, common::OBJ_PROXY_OBJECT, "{version:?}");
            assert_eq!(
                entity_class,
                class_number(&doc, ENTITY_CLASS.0),
                "{version:?}: the proxy entity names no class"
            );
            assert_eq!(
                object_class,
                class_number(&doc, OBJECT_CLASS.0),
                "{version:?}: the proxy object names no class"
            );
        }
    }
}

/// The view mode of a VIEW record. A DWG stores four bits of DXF group 71,
/// the last one (front clip at the eye) as the opposite of DXF bit 16 (front
/// clip not at the eye).
#[cfg(test)]
mod view_mode_tests {
    use super::*;
    use crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
    use crate::tables::View;
    use crate::DxfWriter;

    /// The four view mode bits written for the view `handle`.
    fn dwg_bits(doc: &CadDocument, handle: Handle) -> [bool; 4] {
        let (output, handles, _, _) = DwgObjectWriter::new(doc).unwrap().write();
        let offsets: HashMap<u64, i64> = handles
            .iter()
            .map(|(handle, offset)| (*handle, i64::from(*offset)))
            .collect();
        let offset = usize::try_from(offsets[&handle.value()]).unwrap();
        let reader = DwgObjectReader::new(output, doc.version, offsets).unwrap();
        let (type_code, mut record) = reader.read_record_at(offset).unwrap();
        assert_eq!(type_code, common::OBJ_VIEW);
        reader.read_common_non_entity_data(&mut record, type_code);
        assert_eq!(record.read_variable_text(), "V1");
        if reader.version().r2007_plus() {
            record.read_bit_short(); // xref resolved
        } else {
            record.read_bit(); // xref referenced
            record.read_bit_short(); // xref index
            record.read_bit(); // xref dependent
        }
        record.read_bit_double(); // height
        record.read_bit_double(); // width
        record.read_2raw_double(); // center
        record.read_3bit_double(); // target
        record.read_3bit_double(); // direction
        for _ in 0..4 {
            record.read_bit_double(); // twist, lens length, front and back clip
        }
        std::array::from_fn(|_| record.read_bit())
    }

    /// Group 71 of the only VIEW record in the DXF of `doc`.
    fn dxf_view_mode(doc: &CadDocument) -> i32 {
        let dxf = DxfWriter::new(doc).write_to_vec().unwrap();
        let text = String::from_utf8(dxf).unwrap();
        let mut lines = text.lines().map(str::trim);
        let mut in_view = false;
        while let Some(code) = lines.next() {
            let value = lines.next().expect("a value for each code");
            if code == "0" {
                in_view = value == "VIEW";
            } else if in_view && code == "71" {
                return value.parse().unwrap();
            }
        }
        panic!("no VIEW record with a group 71");
    }

    #[test]
    fn the_front_clip_bit_is_the_opposite_of_dxf_bit_16() {
        for version in [
            DxfVersion::AC1015,
            DxfVersion::AC1018,
            DxfVersion::AC1024,
            DxfVersion::AC1032,
        ] {
            for (front_clipping, bit_16) in [(false, false), (true, false), (true, true)] {
                let mut doc = CadDocument::with_version(version);
                let mut view = View::new("V1");
                view.handle = doc.allocate_handle();
                view.front_clipping = front_clipping;
                view.front_clip_at_eye = bit_16;
                let handle = view.handle;
                doc.views.add(view).unwrap();

                let mode = i32::from(front_clipping) * 2 + i32::from(bit_16) * 16;
                assert_eq!(dxf_view_mode(&doc), mode, "{version:?}");
                assert_eq!(
                    dwg_bits(&doc, handle),
                    [false, front_clipping, false, !bit_16],
                    "{version:?}: DXF 71 = {mode}"
                );
            }
        }
    }
}
