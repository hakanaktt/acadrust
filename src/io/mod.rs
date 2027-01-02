//! File I/O for DXF and DWG formats.
//!
//! | Sub-module | Capabilities |
//! |------------|----------------------------------------------------|
//! | [`dxf`]    | Read/write ASCII and Binary DXF (R12 – R2018+) |
//! | [`dwg`]    | Read/write native DWG binary (R13 – R2018) |
//!
//! The top-level re-exports [`DxfReader`], [`DxfWriter`], [`DwgReader`],
//! and [`DwgWriter`] for quick access.

mod annotative_recompose;
pub mod dwg;
pub mod dxf;
mod leader_codes;
mod loft_parameters;
mod loft_surface_curves;
mod mtext_pieces;
pub mod read;
pub mod recover;
mod r14_hatch;
mod surface_history;

pub(crate) use annotative_recompose::{
    mark_annotative_mtexts, read_annotative_mtext_columns, recompose_annotative_objects,
};
pub(crate) use r14_hatch::convert_r14_hatches;

#[cfg(feature = "import")]
pub mod import;

#[cfg(feature = "export")]
pub mod export;

#[cfg(feature = "import")]
pub mod interchange;

pub use dwg::{DwgReader, DwgWriter};
pub use dxf::{DxfReader, DxfWriter};
pub use read::{
    push_read_diagnostic, ReadDiagnostic, ReadOutcome, ReadStage, ReadStats, SourceFormat,
    MAX_READ_DIAGNOSTICS,
};
pub use recover::RecoverOutcome;
