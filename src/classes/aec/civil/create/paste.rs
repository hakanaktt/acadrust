//! Pasted surfaces (Civil 3D Paste Surface, TBC's "finish replaces
//! existing"): a surface definition that pastes another surface in. The
//! build (`tin_build::build_pasting`) overlays the surface built so far and
//! the pasted surface's drawn triangles with the exact merge
//! (`merge::overlay`, keep new): the pasted surface wins wherever it has
//! triangles, the surface before it is kept elsewhere (in the pasted
//! surface's holes too), and the step along the pasted edge is a wall
//! 1 mm wide outside it. These tests check it through
//! `add_tin_surface_with`.

use super::elevation_ranges::{kept_ranges, put_ranges};
use super::merge::source_triangles;
use super::network::typed;
use super::support::{invalid, put_entity, Body};
use super::tin::{add_tin_surface_with, default_style, rebuild, stored_triangulation, triangulation, write_surface};
use crate::classes::aec::civil::{CivilKind, TinCrossingElevation, TinDefinition, TinOperation, TinSurface};
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::{Handle, Vector3};
use crate::CadDocument;
use std::collections::{HashMap, HashSet};

type Triangles = Vec<[Vector3; 3]>;

/// A TIN surface's definitions and whether it rebuilds itself when a
/// source changes; `None` for anything else, or a record whose definitions
/// are not read.
fn definitions_of(doc: &CadDocument, h: Handle) -> Option<(Vec<TinDefinition>, bool)> {
    let Some(EntityType::Extended(x)) = doc.get_entity(h) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    (a.civil_kind() == Some(CivilKind::TinSurface)).then(|| a.tin_definitions()).flatten()
}

/// The surfaces the definitions paste, in order.
fn pasted(definitions: &[TinDefinition]) -> impl Iterator<Item = Handle> + '_ {
    definitions.iter().filter(|d| d.operation == TinOperation::PasteSurface).filter_map(|d| d.sources.first().map(|&h| Handle::new(h)))
}

/// A composite's members: a surface that rebuilds itself and only pastes
/// surfaces.
fn members(doc: &CadDocument, h: Handle) -> Option<Vec<Handle>> {
    let (definitions, auto) = definitions_of(doc, h)?;
    (auto && !definitions.is_empty() && definitions.iter().all(|d| d.operation == TinOperation::PasteSurface)).then(|| pasted(&definitions).collect())
}

/// The drawn triangles a paste of `h` brings in, in order: a composite's
/// members' (its members' members' ...), so a stack is cut once from the
/// surfaces themselves, else the surface's own.
fn leaves(doc: &CadDocument, h: Handle, path: &mut Vec<Handle>, out: &mut Vec<Triangles>) -> Result<(), DxfError> {
    if path.contains(&h) {
        return Err(invalid("surfaces paste each other in a cycle"));
    }
    match members(doc, h) {
        Some(list) => {
            path.push(h);
            for m in list {
                leaves(doc, m, path, out)?;
            }
            path.pop();
        }
        None => out.push(source_triangles(doc, h).map_err(|_about_a_merge| invalid("a pasted surface is not a surface with triangles"))?),
    }
    Ok(())
}

/// Per definition, the drawn triangles of the surfaces it pastes (none for
/// a definition that pastes nothing), for `tin_build::build_pasting`.
pub(super) fn pasted_surfaces(doc: &CadDocument, definitions: &[TinDefinition]) -> Result<Vec<Vec<Triangles>>, DxfError> {
    definitions
        .iter()
        .map(|d| {
            let mut out = Vec::new();
            if d.operation == TinOperation::PasteSurface {
                let &source = d.sources.first().ok_or_else(|| invalid("a paste definition names no surface"))?;
                leaves(doc, Handle::new(source), &mut Vec::new(), &mut out)?;
            }
            Ok(out)
        })
        .collect()
}

/// Whether `target` is `from` or a surface `from` pastes, directly or
/// through other surfaces.
fn reaches(doc: &CadDocument, from: Handle, target: Handle, seen: &mut HashSet<Handle>) -> bool {
    if from == target {
        return true;
    }
    if !seen.insert(from) {
        return false;
    }
    let next: Vec<Handle> = definitions_of(doc, from).map(|(d, _)| pasted(&d).collect()).unwrap_or_default();
    next.into_iter().any(|h| reaches(doc, h, target, seen))
}

/// A paste definition of `h`, named as the surface.
fn paste_of(doc: &CadDocument, h: Handle) -> Result<TinDefinition, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(h) else { return Err(invalid("a member is not a surface")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("a member is not a surface")) };
    let name = a.surface_name().ok_or_else(|| invalid("a member is not a surface"))?;
    Ok(TinDefinition { operation: TinOperation::PasteSurface, id: [0; 16], texts: vec![name], sources: vec![h.value()] })
}

/// Adds a composite surface (TBC's composite, a stack of Civil 3D Paste
/// Surface definitions): one paste definition per member, in order, so each
/// member wins over the ones before it wherever it has drawn triangles —
/// for example original ground, then the stripping, then today's pickup.
/// Holes in a member show the ones before it; where a member ends inside
/// the ones before it, the step is a wall 1 mm wide outside its edge (see
/// [`add_tin_surface_with`]). The composite rebuilds itself when a member
/// changes: it is stored with the automatic rebuild option, which Civil 3D
/// follows, and [`rebuild_surfaces_pasting`] rebuilds it here. A member
/// that is itself a composite brings in its own members.
///
/// Refused when no members are given, one is given twice, or a member is
/// not a TIN or grid surface with triangles.
pub fn add_tin_surface_composite(doc: &mut CadDocument, name: &str, members: &[Handle], layer: Option<&str>) -> Result<Handle, DxfError> {
    if members.is_empty() {
        return Err(invalid("a composite needs one or more members"));
    }
    let mut seen = HashSet::new();
    if !members.iter().all(|h| seen.insert(*h)) {
        return Err(invalid("a composite member is given twice"));
    }
    let definitions = members.iter().map(|h| paste_of(doc, *h)).collect::<Result<Vec<_>, _>>()?;
    add_tin_surface_with(doc, name, &definitions, true, layer)
}

/// Whether a definition's geometry is kept in the drawing, so a surface
/// built from it can be rebuilt here.
pub(super) fn rebuildable(o: &TinOperation) -> bool {
    matches!(
        o,
        TinOperation::AddPoints(_)
            | TinOperation::PointGroup
            | TinOperation::Breaklines(..)
            | TinOperation::Contours(_)
            | TinOperation::Boundary { .. }
            | TinOperation::AddVertex(_)
            | TinOperation::DeleteVertex(_)
            | TinOperation::MoveVertex { .. }
            | TinOperation::VertexElevation(_)
            | TinOperation::SwapEdge(_)
            | TinOperation::AddLine(..)
            | TinOperation::DeleteLine(_)
            | TinOperation::Raise(_)
            | TinOperation::PasteSurface
            | TinOperation::DrawingObjects { .. }
    )
}

/// Replaces a TIN surface's definitions and rebuilds it in place: the same
/// handle, entity properties (layer, colour ...), name, description and
/// style, with the triangulation the new definitions build from the
/// drawing as it is now (as [`add_tin_surface_with`]). The record is
/// written in this crate's form, so other surface settings the
/// application stored are not kept; the elevation analysis ranges are.
/// Surfaces that paste this one are not rebuilt: call
/// [`rebuild_surfaces_pasting`] for them.
///
/// Refused, changing nothing, when `surface` is not a TIN surface, a
/// definition pastes the surface itself (directly or through other
/// surfaces), or a definition's geometry is not kept in the drawing (a
/// snapshot of stored triangles, an import, a point, TIN or DEM file, a
/// corridor or grading surface, a volume comparison, a transform or a
/// simplification), so it cannot be rebuilt here.
pub fn set_tin_surface_definitions(doc: &mut CadDocument, surface: Handle, definitions: &[TinDefinition], auto_rebuild: bool) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(surface) else { return Err(invalid("not a TIN surface")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("not a TIN surface")) };
    if a.civil_kind() != Some(CivilKind::TinSurface) {
        return Err(invalid("not a TIN surface"));
    }
    if pasted(definitions).any(|h| reaches(doc, h, surface, &mut HashSet::new())) {
        return Err(invalid("surfaces paste each other in a cycle"));
    }
    if !definitions.iter().all(|d| rebuildable(&d.operation)) {
        return Err(invalid("a definition's geometry is not kept in the drawing, so the surface cannot be rebuilt"));
    }
    let common = x.common.clone();
    let name = a.surface_name().unwrap_or_default();
    let strings = a.decode().strings;
    let description = if strings.len() >= 3 { strings[strings.len() - 2].clone() } else { String::new() };
    let style = match a.typed_handles().last() {
        Some((h, 5)) if *h != 0 => *h,
        _ => default_style(doc).ok_or_else(|| invalid("drawing has no surface styles"))?,
    };
    let (tin, hidden, _) = rebuild(doc, definitions, TinCrossingElevation::UseNone)?;
    let ranges = kept_ranges(doc, surface);
    write_surface(doc, common, &name, &description, definitions, auto_rebuild, &tin, &hidden, None, style, true)?;
    if !ranges.is_empty() {
        put_ranges(doc, surface, &ranges)?;
    }
    Ok(())
}

/// Rebuilds the triangles of a TIN surface whose definitions are kept
/// elsewhere (a grading group's surface, made from its gradings) from
/// `geometry`, the definitions the caller works out for it (the gradings'
/// lines as breaklines, their areas as boundaries); the surface keeps its
/// own definitions, automatic rebuild option, name, description, style and
/// elevation ranges. Refused when the surface is not a TIN surface whose
/// definitions are read, or `geometry` cannot be built (see
/// [`set_tin_surface_definitions`]).
pub fn set_tin_surface_triangles(doc: &mut CadDocument, surface: Handle, geometry: &[TinDefinition]) -> Result<(), DxfError> {
    let (own, auto) = definitions_of(doc, surface).ok_or_else(|| invalid("not a TIN surface whose definitions are read"))?;
    if !geometry.iter().all(|d| rebuildable(&d.operation)) || pasted(geometry).next().is_some() {
        return Err(invalid("the surface's geometry is not built from lines and boundaries kept in the drawing"));
    }
    let Some(EntityType::Extended(x)) = doc.get_entity(surface) else { return Err(invalid("not a TIN surface")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("not a TIN surface")) };
    let common = x.common.clone();
    let name = a.surface_name().unwrap_or_default();
    let strings = a.decode().strings;
    let description = if strings.len() >= 3 { strings[strings.len() - 2].clone() } else { String::new() };
    let style = match a.typed_handles().last() {
        Some((h, 5)) if *h != 0 => *h,
        _ => default_style(doc).ok_or_else(|| invalid("drawing has no surface styles"))?,
    };
    let (tin, hidden, _) = rebuild(doc, geometry, TinCrossingElevation::UseNone)?;
    let ranges = kept_ranges(doc, surface);
    write_surface(doc, common, &name, &description, &own, auto, &tin, &hidden, None, style, true)?;
    if !ranges.is_empty() {
        put_ranges(doc, surface, &ranges)?;
    }
    Ok(())
}

/// Makes a TIN surface a grading group's automatic surface: its one
/// definition becomes the grading group (source `group`), rebuilt
/// automatically, as the application keeps the surface it makes for a
/// group. The triangles stay those its present definitions build; name,
/// description, style and elevation ranges stay. Refused when the surface
/// is not a TIN surface whose definitions are read, when they cannot be
/// built (see [`set_tin_surface_definitions`]), or when `group` is not a
/// grading group record.
pub fn set_tin_surface_grading_group(doc: &mut CadDocument, surface: Handle, group: Handle) -> Result<(), DxfError> {
    if !matches!(doc.objects.get(&group), Some(crate::objects::ObjectType::Civil(o)) if o.dxf_name == "AECC_GRADING_GROUP") {
        return Err(invalid("not a grading group record"));
    }
    let (geometry, _) = definitions_of(doc, surface).ok_or_else(|| invalid("not a TIN surface whose definitions are read"))?;
    let own = TinDefinition { operation: TinOperation::GradingGroup, id: [0; 16], texts: vec![String::new()], sources: vec![group.value()] };
    if !geometry.iter().all(|d| rebuildable(&d.operation)) || pasted(&geometry).next().is_some() {
        return Err(invalid("the surface's geometry is not built from lines and boundaries kept in the drawing"));
    }
    let Some(EntityType::Extended(x)) = doc.get_entity(surface) else { return Err(invalid("not a TIN surface")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("not a TIN surface")) };
    let common = x.common.clone();
    let name = a.surface_name().unwrap_or_default();
    let strings = a.decode().strings;
    let description = if strings.len() >= 3 { strings[strings.len() - 2].clone() } else { String::new() };
    let style = match a.typed_handles().last() {
        Some((h, 5)) if *h != 0 => *h,
        _ => default_style(doc).ok_or_else(|| invalid("drawing has no surface styles"))?,
    };
    let (tin, hidden, _) = rebuild(doc, &geometry, TinCrossingElevation::UseNone)?;
    let ranges = kept_ranges(doc, surface);
    write_surface(doc, common, &name, &description, &[own], true, &tin, &hidden, None, style, true)?;
    if !ranges.is_empty() {
        put_ranges(doc, surface, &ranges)?;
    }
    Ok(())
}

/// Gives a TIN surface whose definitions are kept elsewhere (a corridor's
/// surface) the triangulation `tin`, as the caller works it out. Its
/// triangulation block alone is written; every other bit of the record
/// stays. Refused when the surface is not a TIN surface whose definitions
/// are read, when one of them is a snapshot (it holds a triangulation of
/// its own), or when `tin` has no triangles or no bounding corners.
pub fn set_tin_surface_stored_triangles(doc: &mut CadDocument, surface: Handle, tin: &TinSurface) -> Result<(), DxfError> {
    let unread = || invalid("not a TIN surface whose definitions are read");
    let (own, _) = definitions_of(doc, surface).ok_or_else(unread)?;
    if own.iter().any(|d| matches!(d.operation, TinOperation::Kind40(_))) {
        return Err(invalid("the surface holds a snapshot"));
    }
    let (tin, hidden) = stored_triangulation(tin)?;
    if tin.triangles.is_empty() {
        return Err(invalid("the triangulation has no triangles"));
    }
    let Some(EntityType::Extended(x)) = doc.get_entity(surface) else { return Err(unread()) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(unread()) };
    let (data, start, end) = a.main_stream().ok_or_else(unread)?;
    let (from, to) = crate::classes::aec::civil::tin::triangulation_span(data, start, end).ok_or_else(unread)?;
    let part = |from: usize, to: usize| -> Vec<bool> { (from..to).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect() };
    let (before, after) = (part(start, from), part(to, end));
    let body = Body { refs: a.typed_handles().into_iter().map(typed).collect(), strings: a.decode().strings };
    let common = x.common.clone();
    put_entity(
        doc,
        "AECC_TIN_SURFACE",
        common,
        |w| {
            before.iter().for_each(|b| w.write_bit(*b));
            triangulation(w, &tin, &hidden);
            after.iter().for_each(|b| w.write_bit(*b));
        },
        body,
    )?;
    Ok(())
}

/// Rebuilds a TIN surface in place from its own definitions and the
/// drawing as it is now (see [`set_tin_surface_definitions`], which
/// refuses the same surfaces), for example after a pasted surface changed.
pub fn rebuild_tin_surface(doc: &mut CadDocument, surface: Handle) -> Result<(), DxfError> {
    let (definitions, auto) = definitions_of(doc, surface).ok_or_else(|| invalid("not a TIN surface whose definitions are read"))?;
    set_tin_surface_definitions(doc, surface, &definitions, auto)
}

/// Rebuilds, after `changed` changed, every surface that pastes it and
/// rebuilds itself when a source changes (a composite, or a surface whose
/// definitions paste it with the automatic rebuild option), and in turn
/// the ones that paste those: each after the surfaces it pastes. Returns
/// them in the order rebuilt. A surface without the option keeps its
/// triangles (as Civil 3D marks it out of date), and the surfaces pasting
/// it are not rebuilt through it.
///
/// Refused, at the first surface that cannot be rebuilt, when surfaces
/// paste each other in a cycle or one cannot be rebuilt here (see
/// [`set_tin_surface_definitions`]).
pub fn rebuild_surfaces_pasting(doc: &mut CadDocument, changed: Handle) -> Result<Vec<Handle>, DxfError> {
    // The surfaces that rebuild themselves, with the surfaces they paste.
    let mut pastes: HashMap<Handle, Vec<Handle>> = HashMap::new();
    let handles: Vec<Handle> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.civil_kind() == Some(CivilKind::TinSurface) => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        })
        .collect();
    for h in handles {
        if let Some((d, true)) = definitions_of(doc, h) {
            pastes.insert(h, pasted(&d).collect());
        }
    }
    // The ones `changed` reaches.
    let mut reached: HashSet<Handle> = HashSet::new();
    let mut todo = vec![changed];
    while let Some(h) = todo.pop() {
        #[expect(clippy::iter_over_hash_type, reason = "fills a set")]
        for (s, list) in &pastes {
            if list.contains(&h) && reached.insert(*s) {
                todo.push(*s);
            }
        }
    }
    if reached.contains(&changed) {
        return Err(invalid("surfaces paste each other in a cycle"));
    }
    // Each after the reached surfaces it pastes.
    let mut order = Vec::new();
    let mut left: Vec<Handle> = reached.iter().copied().collect();
    left.sort_unstable_by_key(|h| h.value());
    while !left.is_empty() {
        let ready: Vec<Handle> = left.iter().copied().filter(|s| !pastes[s].iter().any(|p| left.contains(p))).collect();
        if ready.is_empty() {
            return Err(invalid("surfaces paste each other in a cycle"));
        }
        left.retain(|s| !ready.contains(s));
        order.extend(ready);
    }
    for h in &order {
        rebuild_tin_surface(doc, *h)?;
    }
    Ok(order)
}
