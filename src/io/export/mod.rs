//! Export a [`CadDocument`](crate::CadDocument) to external 3D formats.
//!
//! | Sub-module | Format | Content |
//! |------------|--------|---------|
//! | [`gltf`] | `.glb` (binary glTF 2.0) | ACIS solids, regions, bodies, surfaces, and meshes |
//!
//! The exporters are built on the scene compiler in [`render`](crate::render),
//! so layer colours, block inserts, and visibility resolve exactly as they do
//! on screen. Enable the `export` feature.
//!
//! ```rust,ignore
//! use acadrust::io::export::gltf::{export_document, GlbOptions};
//!
//! let doc = acadrust::DwgReader::from_file("oven.dwg")?.read()?;
//! let options = GlbOptions { chord_tolerance: Some(0.1), ..GlbOptions::default() };
//! let export = export_document(&doc, &options);
//! std::fs::write("oven.glb", &export.glb)?;
//! ```

pub mod gltf;

pub use gltf::{
    assemble_glb, export_document, export_document_by_entity, export_document_parts,
    gltf_translation, scene_to_glb, AssemblyError, AssemblyNode, ExportReport, GapRepairReport,
    GlbExport, GlbOptions, PartsExport, SceneGlbOptions,
};
