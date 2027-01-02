//! # acadrust
//!
//! A pure Rust library for reading, writing, and inspecting CAD files in DXF
//! (ASCII and binary) and native binary DWG formats. DXF support spans R12
//! through R2018+; DWG support spans R12 through R2018+.
//!
//! ## Highlights
//!
//! - **48 top-level [`EntityType`] variants** for geometry, annotations,
//!   dimensions, meshes, solids, regions, bodies, and surfaces.
//! - **ACIS/SAT/SAB** parsing and writing, including solid history and primitive
//!   builders.
//! - **Tables and objects** for layers, styles, dictionaries, layouts, fields,
//!   materials, and associative data.
//! - **Failsafe reads** with bounded [`ReadDiagnostic`] values and aggregate
//!   [`ReadStats`] returned by [`DxfReader::read_with_stats`] and
//!   [`DwgReader::read_with_stats`].
//! - **Automatic code-page handling** for older drawings.
//! - Optional Serde serialization and 3D import support.
//! - **Toolset classes** behind opt-in features: each vertical toolset's
//!   records (AEC, Arch, MEP, Civil, Mechanical, Plant, Map, Raster) get their own
//!   variant. With a feature off, its records stay
//!   unknown objects and are written back as stored. See [`classes::Toolset`].
//!
//! ## Feature Flags
//!
//! | Feature | Default | Description |
//! |---------|---------|-------------|
//! | `parallel` | Yes | Rayon parallelism for native DWG reading and writing. |
//! | `serde` | No | Enables `serde::Serialize` and `serde::Deserialize` implementations. |
//! | `import` | No | Enables STL, COLLADA, OBJ, glTF/GLB, and FBX importers. |
//! | `render-compile` | No | Enables the display compiler (`render`) with SHX fonts only. |
//! | `render` | No | Adds TrueType fonts and image decoding to the display compiler, with no GPU dependency; implies `render-compile`. |
//! | `gpu` | No | Adds the wgpu draw path (`Renderer`, `render_rgba`); implies `render`. |
//! | `export` | No | Enables GLB export of 3D solids and meshes (`io::export`); implies `render-compile`. |
//! | `pdf-underlay` | No | Draws the pages of PDF underlays, text included, through `hayro-interpret`; implies `render`. Needs Rust 1.92; inactive on `wasm32` and under `panic = "abort"`. |
//! | `aec` | No | Shared AEC platform records, property sets, multi-view blocks, and native record edits (`classes::aec`). |
//! | `arch` | No | Architecture records, constructors, and edits (`classes::aec::arch`); implies `aec`. |
//! | `mep` | No | MEP (building systems) records; implies `aec`. |
//! | `civil` | No | Civil records and their decoders (`classes::aec::civil`); implies `aec`. |
//! | `mechanical` | No | Mechanical records. |
//! | `plant` | No | Plant (piping) records. |
//! | `map` | No | Map records (`classes::map3d`). |
//! | `raster` | No | Raster image records. |
//! | `toolsets` | No | Every toolset feature above. |
//!
//! ```toml
//! [dependencies]
//! acadrust = { version = "0.7.0", features = ["serde", "import"] }
//! ```
//!
//! Use `default-features = false` to omit acadrust's Rayon dependency and run
//! DWG work sequentially on the calling thread:
//!
//! ```toml
//! [dependencies]
//! acadrust = { version = "0.7.0", default-features = false }
//! ```
//!
//! Cargo features are additive, so another dependency can enable `parallel`.
//! Applications already disabling default features must explicitly enable
//! `parallel` to retain native parallelism. WebAssembly stays sequential.
//!
//! ## Limit DWG Concurrency
//!
//! With `parallel` enabled on native targets, DWG reads and writes use the
//! current Rayon pool, falling back to Rayon's shared global pool. Add
//! `rayon = "1"` to your application's dependencies, create a pool once, and
//! reuse it for all batches to share a worker limit with acadrust's internal
//! work:
//!
//! ```rust,no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! # #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
//! # {
//! use acadrust::DwgReader;
//! use rayon::prelude::*;
//!
//! let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
//! let paths = ["first.dwg", "second.dwg"];
//! let counts: Vec<usize> = pool.install(|| {
//!     paths.par_iter().map(|path| {
//!         let mut reader = DwgReader::from_file(path)?;
//!         let doc = reader.read()?;
//!         Ok(doc.entities().count())
//!     }).collect::<acadrust::Result<_>>()
//! })?;
//! println!("Entity counts: {counts:?}");
//! # }
//! # Ok(())
//! # }
//! ```
//!
//! Wrap DWG writes in `pool.install` too. Calls outside this pool and separate
//! pools are not covered by its limit. A one-thread pool still uses a Rayon
//! worker; disabling `parallel` keeps acadrust's work on its calling thread.
//!
//! ## Quick Start — DXF
//!
//! ```rust,no_run
//! use acadrust::DxfReader;
//! use acadrust::DxfWriter;
//!
//! # fn main() -> acadrust::Result<()> {
//! let doc = DxfReader::from_file("input.dxf")?.read()?;
//! println!("Entities: {}", doc.entities().count());
//! DxfWriter::new(&doc).write_to_file("output.dxf")?;
//! # Ok(())
//! # }
//! ```
//!
//! ## Quick Start — DWG
//!
//! ```rust,no_run
//! use acadrust::{CadDocument, Color, DwgReader, DwgWriter, EntityType, Line};
//!
//! # fn main() -> acadrust::Result<()> {
//! let mut reader = DwgReader::from_file("input.dwg")?;
//! let doc = reader.read()?;
//! println!("Entities: {}", doc.entities().count());
//!
//! let mut output = CadDocument::new();
//! let mut line = Line::from_coords(0.0, 0.0, 0.0, 100.0, 50.0, 0.0);
//! line.common.color = Color::RED;
//! output.add_entity(EntityType::Line(line))?;
//! DwgWriter::write_to_file("output.dwg", &output)?;
//! # Ok(())
//! # }
//! ```
//!
//! ## Failsafe Reading and Diagnostics
//!
//! Set [`DxfReaderConfiguration::failsafe`] to continue past recoverable
//! record errors. The returned [`ReadOutcome`] contains the document plus
//! source/decode counts and structured diagnostics; strict mode remains the
//! default.
//!
//! ```rust,no_run
//! use acadrust::{DxfReader, DxfReaderConfiguration};
//!
//! # fn main() -> acadrust::Result<()> {
//! let config = DxfReaderConfiguration { failsafe: true, ..Default::default() };
//! let outcome = DxfReader::from_file("drawing.dxf")?
//!     .with_configuration(config)
//!     .read_with_stats()?;
//! println!("{} entities, {} diagnostics", outcome.stats.output_entities,
//!     outcome.stats.diagnostics.len());
//! # Ok(())
//! # }
//! ```
//!
//! ## Optional 3D Imports
//!
//! With `features = ["import"]`, `import_file` auto-detects STL, COLLADA,
//! OBJ, glTF/GLB, and FBX by extension and converts them to a [`CadDocument`].
//!
//! ```rust,no_run
//! # fn main() -> acadrust::Result<()> {
//! # #[cfg(feature = "import")]
//! # {
//! use acadrust::{import_file, ImportConfig};
//!
//! let doc = import_file("model.glb", &ImportConfig::default())?;
//! println!("Imported {} entities", doc.entities().count());
//! # }
//! # Ok(())
//! # }
//! ```
//!
//! ## Serde
//!
//! With `features = ["serde"]`, document types implement Serde traits and can
//! be serialized to JSON using your chosen JSON crate.
//!
//! ```rust,no_run
//! # fn main() -> acadrust::Result<()> {
//! # #[cfg(feature = "serde")]
//! # {
//! use acadrust::{CadDocument, DxfReader};
//!
//! let doc = DxfReader::from_file("drawing.dxf")?.read()?;
//! let json = serde_json::to_string(&doc).unwrap();
//! let restored: CadDocument = serde_json::from_str(&json).unwrap();
//! assert_eq!(restored.entities().count(), doc.entities().count());
//! # }
//! # Ok(())
//! # }
//! ```
//!
//! ## Toolsets
//!
//! [`classes::toolset_of`] names the toolset of a registered class from its
//! C++ class name, then its application, then its DXF name. A drawing read
//! with that toolset's feature on keeps the record in its own
//! [`entities::ExtendedEntityData`] / [`objects::ObjectType`] variant;
//! `toolset_record` reaches the stored record of any of them.
//!
//! With the `raster` feature, `classes::raster` reads an embedded raster
//! image as a [`RasterImage`](entities::RasterImage) and writes an edited one
//! back into its record, and reads its definition and the source of its
//! pixels.
//!
//! ## AEC
//!
//! With the `aec` feature, `classes::aec` provides the shared AEC platform
//! model (envelope decoding, field-level record reading/writing, property sets,
//! and multi-view blocks). With the `arch` feature (which implies `aec`),
//! `classes::aec::arch` recognizes Architecture and structural classes.
//! A same-version DWG save preserves the native class body. `wall`, `door`,
//! and `window` build an AC1032 drawing from parameters. `decode` reads any
//! AEC class, and supported setters update native parameters together with
//! cached graphics. The calling guide is
//! [src/classes/aec/API.md](https://github.com/hakanaktt/acadrust/blob/main/src/classes/aec/API.md).
//!
//! ## Module Overview
//!
//! | Module | Contents |
//! |--------|----------|
//! | [`document`] | [`CadDocument`] — central drawing container |
//! | [`entities`] | 48 top-level entity variants |
//! | [`entities::modification`] | Entity explosion, mirroring, transforms, and translation |
//! | [`tables`] | Table entries such as [`Layer`] and [`LineType`] |
//! | [`objects`] | Non-graphical objects, dictionaries, layouts, and styles |
//! | [`types`] | Primitives such as [`Vector3`], [`Color`], and [`DxfVersion`] |
//! | [`io`] | DXF, DWG, and optional import readers and writers |
//! | [`entities::acis`] | ACIS/SAT/SAB parsing, writing, and primitive builders |
//! | [`notification`] | Structured parse notifications and recovery counts |
//! | [`classes::toolset`] | Toolset of a registered class and the stored record every toolset shares |
//! | `classes::aec` | Shared AEC platform records, property sets, multi-view blocks, and field edits (`aec`) |
//! | `classes::aec::arch` | ACAD Arch entities, objects, constructors, and edits (`arch`) |
//! | `classes::aec::civil` | Civil class catalog and TIN surface geometry (`civil`) |
//!
//! ## File Version Support
//!
//! | Code | ACAD | DXF | DWG |
//! |------|---------|-----|-----|
//! | AC1009 | R11/R12 | R/W | R/W |
//! | AC1012 | R13 | R/W | R/W |
//! | AC1014 | R14 | R/W | R/W |
//! | AC1015 | 2000 | R/W | R/W |
//! | AC1018 | 2004 | R/W | R/W |
//! | AC1021 | 2007 | R/W | R/W |
//! | AC1024 | 2010 | R/W | R/W |
//! | AC1027 | 2013 | R/W | R/W |
//! | AC1032 | 2018+ | R/W | R/W |
//!
//! DXF R11/R12 is written as R13 unless requested explicitly with
//! [`DxfWriter::with_version`](io::dxf::DxfWriter::with_version), which emits a
//! genuine R12 file and converts newer entities to R12 entities.
//!
//! `R/W` describes the format-level reader and writer paths. Entity
//! availability varies by file version. See the
//! [R11/R12 support status](https://github.com/hakanaktt/acadrust/blob/main/src/docs/ac1009_support.md)
//! for confirmed AC1009 fidelity gaps. DXF export promotes R11/R12 documents to
//! R13 or later. Compatibility results describe tested fixtures and CAD-engine
//! audits rather than a guarantee for every possible drawing.

#![doc(
    html_logo_url = "https://raw.githubusercontent.com/hakanaktt/acadrust/main/assets/logo/icon.svg",
    html_favicon_url = "https://raw.githubusercontent.com/hakanaktt/acadrust/main/assets/logo/favicon.svg"
)]
#![expect(missing_docs, reason = "many public items have no doc comment yet")]
#![warn(rustdoc::missing_crate_level_docs)]
#![cfg_attr(test, expect(clippy::string_slice, reason = "a test that cuts a character fails, as an index or an unwrap does"))]

pub mod classes;
pub mod compound_file;
pub mod count;
mod current_transparency;
pub mod document;
pub mod entities;
pub mod error;
pub mod fields;
pub mod io;
pub mod layer_state;
pub mod nested_copy;
pub mod notification;
pub mod objects;
pub mod plot_style;
pub mod sheet_set;
pub mod shx;
pub mod tables;
pub mod types;
pub mod vba;
pub mod xdata;

// Re-export commonly used types
pub use audit::{
    AuditIssue, AuditIssueCode, AuditLocation, AuditReport, AuditSeverity, RepairAction,
    RepairReport,
};
pub use error::{DxfError, Result};
pub use types::{
    BoundingBox2D, BoundingBox3D, Color, DxfVersion, Handle, LineWeight, Transparency, Vector2,
    Vector3,
};

// Re-export entity types
pub use entities::{
    Arc, CheckedProxyGraphicRecord, CheckedProxyGraphics, Circle, Ellipse, EmbeddedEntity, Entity,
    EntityType, Line, LwPolyline, MText, Point, Polyline, ProxyGraphicCommand, ProxyGraphicError,
    ProxyGraphicErrorReason, ProxyGraphicRecord, ProxyGraphics, ProxyLegacyText,
    ProxyLegacyTextStyle, ProxyLwPolyline, ProxyStyledUnicodeText, ProxyUnicodeText, Spline, Text,
};

// Re-export table types
pub use tables::{
    AppId, BlockRecord, DimStyle, Layer, LineType, Table, TableEntry, TextStyle, Ucs, VPort, View,
    VxTableRecord,
};

// Re-export document
pub use document::{
    BlockGraph, CadDocument, FileDependency, GeoAxis, GeoCoordinateSystem,
    GeoCoordinateSystemKind, HandleReservation, HandleReservationError,
    HandleReservationIter, InvertedClip, Preview, PreviewFormat, SemanticEntityV1,
    SemanticInventoryV1,
    SemanticNodeV1, SemanticObjectV1, SemanticPartV1, SemanticReferenceV1,
    SemanticRelationshipKindV1, SemanticTableRecordV1, SolidHistoryGraph,
    SEMANTIC_INVENTORY_VERSION,
};
pub use layer_state::{LayerState, LayerStateLayer, LayerStateMask};

// Re-export I/O types
pub use io::dwg::{DwgReadOptions, DwgReader, DwgWriteDiagnostic, DwgWriter, MeshFaceBudget};
pub use io::dxf::{DxfOmission, DxfReader, DxfReaderConfiguration, DxfWriter};
pub use io::read::{
    push_read_diagnostic, ReadDiagnostic, ReadOutcome, ReadStage, ReadStats, SourceFormat,
    MAX_READ_DIAGNOSTICS,
};
pub use io::recover::RecoverOutcome;

// Re-export ACIS types
pub use entities::acis::primitives;
pub use entities::acis::{SabReader, SabWriter, SatParser, SatWriter};
pub use entities::acis::{SatDocument, SatHeader, SatPointer, SatRecord, SatToken, SatVersion};

// Re-export import types (when `import` feature is enabled)
#[cfg(feature = "import")]
pub use io::import::{
    import_file, ColladaImporter, FbxImporter, GltfImporter, ImportConfig, ImportFormat,
    ObjImporter, StlImporter,
};

/// Library version
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod audit;

#[cfg(feature = "render-compile")]
pub mod render;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version() {
        assert!(!VERSION.is_empty());
    }

    #[test]
    fn test_cad_document_creation() {
        let doc = CadDocument::new();
        assert_eq!(doc.version, DxfVersion::AC1032);

        let doc2 = CadDocument::with_version(DxfVersion::AC1015);
        assert_eq!(doc2.version, DxfVersion::AC1015);
    }
}

mod drawing_variables;

mod hatch_origin;
