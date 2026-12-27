//! The surface engine: what a TIN or grid record is built from, worked out
//! outside the codec. The codec reads a surface's definitions and sources
//! from the drawing and writes the records; triangulating, overlaying and
//! comparing surfaces is the engine's work, which the application sets once
//! with [`set_surface_engine`]. Without one, adding or rebuilding a surface
//! that needs a build is refused; surfaces of given triangles
//! ([`add_tin_surface_from_triangles`](super::add_tin_surface_from_triangles)),
//! copies and empty surfaces need none.

use std::sync::OnceLock;

use super::support::invalid;
use super::MergeKeep;
use crate::classes::aec::civil::{GridColumn, TinBoundaryType, TinCrossingElevation, TinDefinition};
use crate::error::DxfError;
use crate::types::{Vector2, Vector3};
#[cfg(test)]
use crate::classes::aec::civil::TinOperation;

/// A surface's stored triangulation: the four bounding corners first, then
/// the points; counter-clockwise triangles, the ones that use a corner
/// hidden.
#[derive(Debug, Clone, PartialEq)]
pub struct Triangulation {
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<[usize; 3]>,
}

/// Points, counter-clockwise triangles and hidden flags of an overlay.
pub type Overlay = (Vec<Vector3>, Vec<[usize; 3]>, Vec<bool>);

/// The nodes of a grid volume, origin (0, 0).
#[derive(Debug, Clone, PartialEq)]
pub struct GridNodes {
    pub first_column: i32,
    pub first_row: i32,
    pub rows: u32,
    pub columns: Vec<GridColumn>,
}

/// The computations a surface record is built from.
pub trait SurfaceEngine: Send + Sync {
    /// The stored triangulation `definitions` build, sources already
    /// resolved to geometry, and its hidden flags. `pasted` holds, per
    /// definition, the drawn triangles of each surface it pastes; `unit` is
    /// metres per drawing unit. `None`: the definitions do not build.
    fn build(&self, definitions: &[TinDefinition], crossing: TinCrossingElevation, pasted: &[Vec<Vec<[Vector3; 3]>>], unit: f64) -> Option<(Triangulation, Vec<bool>)>;

    /// The overlay of surfaces' drawn triangles under `keep`.
    fn overlay(&self, sources: &[Vec<[Vector3; 3]>], keep: MergeKeep, unit: f64) -> Result<Overlay, String>;

    /// The comparison's elevation minus the base's on the overlay of both,
    /// limited by boundaries (each a type and its closed rings).
    fn volume_overlay(&self, base: &[[Vector3; 3]], comparison: &[[Vector3; 3]], unit: f64, boundaries: &[(TinBoundaryType, Vec<Vec<Vector3>>)]) -> Result<Overlay, String>;

    /// The comparison's elevation minus the base's at every node of a grid
    /// of `spacing` and `orientation` (radians) over the surfaces' overlap.
    fn grid_volume(&self, base: Vec<[Vector3; 3]>, comparison: Vec<[Vector3; 3]>, spacing: Vector2, orientation: f64) -> Result<GridNodes, String>;
}

static ENGINE: OnceLock<&'static dyn SurfaceEngine> = OnceLock::new();

/// Sets the surface engine, once; `false` when one is set already.
pub fn set_surface_engine(engine: &'static dyn SurfaceEngine) -> bool {
    ENGINE.set(engine).is_ok()
}

pub(super) fn engine() -> Result<&'static dyn SurfaceEngine, DxfError> {
    #[cfg(test)]
    ENGINE.get_or_init(|| &test_engine::TEST_ENGINE);
    ENGINE.get().copied().ok_or_else(|| invalid("no surface engine is set: building a surface needs one (set_surface_engine)"))
}

#[cfg(test)]
mod test_engine {
    use super::*;
    include!("../../../../../tests/support/surface_engine.rs");
}
