//! The watershed label-style reference, made by the crate alone: a fresh
//! AC1032 drawing gains a TIN surface (which brings the surface styles),
//! a watershed label style and the reference between them, and is
//! written out for the application check. Reads the written file back
//! and prints what it holds.
//!
//! Usage: `cargo run --example watershed_style_acceptance -- [out.dwg]`
//! (default `wshedstyle_created_by_crate.dwg` beside the current
//! directory's parent, the lane's `out` folder in the lane run).

#![expect(clippy::print_stdout, reason = "a command-line acceptance probe")]

use acadrust::classes::aec::civil::{add_new_label_style, add_tin_surface, default_surface_style, set_surface_watershed_label_style, NewLabelKind};
use acadrust::objects::ObjectType;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};

/// The codec builds no surfaces: the acceptance run carries the tests'
/// engine (see `tests/support/surface_engine.rs`).
mod engine_support {
    pub use acadrust::classes::aec::civil::{GridNodes, MergeKeep, Overlay, SurfaceEngine, TinBoundaryType, TinCrossingElevation, TinDefinition, TinOperation, Triangulation};
    pub use acadrust::types::{Vector2, Vector3};
    pub mod engine {
        use super::*;
        include!("../tests/support/surface_engine.rs");
    }
}

fn main() {
    acadrust::classes::aec::civil::set_surface_engine(&engine_support::engine::TEST_ENGINE);
    let out = std::env::args().nth(1).unwrap_or_else(|| "wshedstyle_created_by_crate.dwg".to_string());
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1032;
    let pts = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 1.0), Vector3::new(0.0, 10.0, 2.0)];
    let surface = add_tin_surface(&mut doc, "S", &pts, None).expect("the surface");
    let style = default_surface_style(&doc).expect("the surface style");
    let label = add_new_label_style(&mut doc, NewLabelKind::SurfaceWatershed, "Watershed B1", |_| {}).expect("the watershed label style");
    set_surface_watershed_label_style(&mut doc, style, label).expect("the reference");
    DwgWriter::write_to_file(std::path::Path::new(&out), &doc).expect("the file writes");
    let back = DwgReader::from_file(&out).expect("the file reopens").read().expect("the file parses");
    let read = |h: Handle| match back.objects.get(&h) {
        Some(ObjectType::Civil(a)) => a.clone(),
        _ => panic!("object {h:?} missing from the written file"),
    };
    let s = read(style);
    let t = read(label);
    println!("surface {surface:?}; surface style {style:?} \"{}\"; label style {label:?} \"{}\"", s.decode().strings.first().cloned().unwrap_or_default(), t.label_style_name().unwrap_or_default());
    println!("surface style's watershed reference = {:?} (key 0x0F00B44D)", s.surface_watershed_label_style());
    println!("written {out}");
}
