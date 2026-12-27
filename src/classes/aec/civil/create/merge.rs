//! Merging TIN surfaces: the lower (or higher) of two or more surfaces
//! everywhere, as one static TIN surface. The overlay itself is the
//! surface engine's ([`SurfaceEngine::overlay`](super::SurfaceEngine::overlay)).

use super::support::*;
use super::tin::add_tin_surface_from_triangles;
use crate::error::DxfError;
use crate::types::{Handle, Vector3};
use crate::CadDocument;

/// Which elevation a merge keeps where surfaces overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeKeep {
    /// The lowest surface.
    Minimum,
    /// The highest surface.
    Maximum,
    /// The later surface: each one wins wherever it is, over the ones
    /// before it (keep new; Civil 3D's Paste Surface, TBC's "finish
    /// replaces existing").
    Last,
}

/// Adds a TIN surface that is the lowest (or highest) of `surfaces`:
/// wherever two or more of them cover a point, the merged surface is at the
/// lowest (highest) of their elevations there; wherever one covers it
/// alone, at that one; and nowhere else, so holes stay holes unless another
/// surface covers them. Inside one triangle of each surface both are
/// planes, so each triangle overlap is kept whole, or split along the line
/// where the two planes cross. Along the edge of a surface the lowest
/// (highest) elevation wins, so the overlap is exact; where a lower
/// surface ends inside a higher one, the step between them is a wall 1 mm
/// wide outside that edge (a TIN cannot hold a vertical step).
/// Surfaces that share an edge (adjacent design surfaces) join along it.
///
/// With [`MergeKeep::Last`] each surface wins wherever it is over the ones
/// before it, whatever the elevations: where a later surface ends inside
/// an earlier one, the step is the same 1 mm wall outside the later
/// surface's edge (its elevation on the edge, the earlier surface's 1 mm
/// outside), and in a later surface's hole the earlier one shows.
///
/// Points are placed on a grid of 2^-24 m (about 0.06 micrometres), so a
/// source point moves by at most 0.05 micrometres in plan. The grid, the
/// micrometre and the wall are in metres: the drawing's coordinates are
/// converted by its linear unit (INSUNITS; a unitless drawing is taken to
/// be in metres), so the wall is 1 mm in a millimetre or a feet drawing too.
///
/// The result is a static surface of its own triangles (as
/// [`add_tin_surface_from_triangles`]); the sources are read, not kept as
/// a definition. Refused when fewer than two surfaces are given, one is
/// given twice, a handle is not a TIN or grid surface with triangles, or a
/// surface's drawn triangles overlap.
pub fn add_tin_surface_merged(doc: &mut CadDocument, name: &str, surfaces: &[Handle], keep: MergeKeep, layer: Option<&str>) -> Result<Handle, DxfError> {
    if surfaces.len() < 2 {
        return Err(invalid("a merge needs two or more surfaces"));
    }
    let mut seen = std::collections::HashSet::new();
    if !surfaces.iter().all(|h| seen.insert(*h)) {
        return Err(invalid("a merge source is given twice"));
    }
    let sources = surfaces.iter().map(|h| source_triangles(doc, *h)).collect::<Result<Vec<_>, _>>()?;
    let (vertices, triangles, hidden) = super::engine::engine()?.overlay(&sources, keep, metres_per_unit(doc)).map_err(|e| invalid(&e))?;
    add_tin_surface_from_triangles(doc, name, &vertices, &triangles, &hidden, layer)
}

/// Metres per drawing unit (INSUNITS); a unitless drawing is taken to be
/// in metres.
pub(super) fn metres_per_unit(doc: &CadDocument) -> f64 {
    match doc.header.insertion_units {
        1 => 0.0254,
        2 => 0.3048,
        3 => 1609.344,
        4 => 0.001,
        5 => 0.01,
        7 => 1000.0,
        8 => 2.54e-8,
        9 => 2.54e-5,
        10 => 0.9144,
        11 => 1e-10,
        12 => 1e-9,
        13 => 1e-6,
        14 => 0.1,
        15 => 10.0,
        16 => 100.0,
        17 => 1e9,
        18 => 1.495_978_707e11,
        19 => 9.460_730_472_580_8e15,
        20 => 3.085_677_581_491_367e16,
        21 => 1200.0 / 3937.0,
        _ => 1.0,
    }
}

/// A source surface's drawn triangles with a plan area.
pub(super) fn source_triangles(doc: &CadDocument, h: Handle) -> Result<Vec<[Vector3; 3]>, DxfError> {
    use crate::entities::{EntityType, ExtendedEntityData};
    let Some(EntityType::Extended(x)) = doc.get_entity(h) else { return Err(invalid("a merge source is not a surface")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("a merge source is not a surface")) };
    let tin = a.tin_surface().or_else(|| a.grid_surface().map(|g| g.to_tin())).ok_or_else(|| invalid("a merge source is not a surface"))?;
    let tris: Vec<[Vector3; 3]> = tin.visible_triangles().filter(|[a, b, c]| proper((a.x, a.y), (b.x, b.y), (c.x, c.y))).collect();
    if tris.is_empty() {
        return Err(invalid("a merge source surface has no triangles"));
    }
    Ok(tris)
}

/// Counter-clockwise and not degenerate, by the test
/// `add_tin_surface_from_triangles` applies.
pub(super) fn proper(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let longest = [(a, b), (b, c), (c, a)].iter().map(|(p, q)| (q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).fold(0.0, f64::max);
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) > 1e-12 * longest
}
