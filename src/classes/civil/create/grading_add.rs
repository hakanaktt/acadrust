//! A new grading on a graded site: Grade to Distance from a lone feature
//! line, on one side, the application's Create Grading for one segment.
//!
//! Capture provenance: one drawing graded once per stage with the
//! application's Grading Creation Tools (2026-12-22): the same two-point
//! feature line graded with Grade to Distance left (10 at 2:1 twice, 15
//! at 2:1, 10 at 3:1, under another style, in another group) and right
//! (10 at 2:1, 8 at 4:1), and a second, shorter feature line at another
//! elevation graded left (8 at 4:1 up, 10 at 2:1 down). Each stage changes the site's container, the
//! criteria the grading uses (a copy of it joins the drawing), three new
//! feature lines, the new grading and its group, and nothing else of the
//! site.
//!
//! What the stages show, and this writer writes:
//!
//! - The criteria copy (`AECC_GRADING_CRITERIA` owned by the criteria):
//!   the criteria's keys of its distance form, the slope typed at both
//!   slope keys, the distance typed, the creation time at both times;
//!   its id joins the criteria's derived list, its reference the
//!   criteria's references, its name the criteria's names; the criteria
//!   keeps the typed distance and slope.
//! - The container: two elevation keys (the footprint's start and end,
//!   the side in their flag word), a group element and its face element
//!   (the face's solid a four-sided plane: footprint, end projection,
//!   daylight, start projection), two nodes (the daylight's ends), three
//!   edges (daylight, start and end projection) and a graph face; the
//!   footprint's edge names the keys and the group, its first point the
//!   0x30 marks, its sides the new face.
//! - The container's references, in its lists' order: a key takes the
//!   copy (after a null), a group its styles, group and grading, a face
//!   four of the container, an edge its feature line, a graph face its
//!   grading.
//! - The three feature lines (no style), the grading (its anchor at the
//!   face's centre, at the mean of the footprint's elevation and the
//!   face's; its section counter the graph face; its run the footprint's
//!   edge and the group element) and the group's new member.
//!
//! Refused, by name: anything the stages do not show — a footprint that
//! is not a lone straight two-point feature line with free ends and one
//! elevation, a criteria not of the distance form, a level slope, a
//! container whose lists'
//! hash order would change, whose element references cannot be placed by
//! their neighbours, or that holds list forms whose references are not
//! known.

use super::super::alignment::KeyValue;
use super::super::bits::Bits;
use super::super::topology::element;
use super::grading_edit::{qualified_criteria, CriteriaBody};
use super::grading_entity::{face_skeleton, write_grading, GradingSkeleton};
use super::site::write_feature_line;
use super::support::*;
use crate::entities::acis::asm_sab::{AsmClass, AsmHeader, AsmModel, AsmSabWriter};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::objects::ObjectType;
use crate::types::Handle;
use crate::CadDocument;

/// A grading by Grade to Distance from a feature line (see
/// [`add_grading_to_distance`]).
#[derive(Debug, Clone, PartialEq)]
pub struct GradeToDistance {
    /// The footprint: a lone two-point feature line of a site.
    pub feature_line: Handle,
    /// The grading group (`AECC_GRADING_GROUP`) of the footprint's site,
    /// without gradings yet.
    pub group: Handle,
    /// The criteria (`AECC_GRADING_CRITERIA`) of distance form.
    pub criteria: Handle,
    /// The grading style (`AECC_GRADING_STYLE`).
    pub style: Handle,
    /// The side: left of the footprint's direction, else right.
    pub left: bool,
    /// The distance to grade to, drawing units, above 0.
    pub distance: f64,
    /// The slope, rise over run (2:1 = 0.5): above 0 upward, below 0
    /// downward, not 0.
    pub slope: f64,
    /// The daylight's two ends, across from the footprint's start and
    /// end: the footprint graded to `distance` at `slope` on the side. The
    /// caller solves them; the record stores them as given.
    pub daylight: [[f64; 3]; 2],
    /// The layer of the grading and its feature lines.
    pub layer: String,
    /// Who creates it (the criteria copy's creator and modifier).
    pub user: String,
    /// When, UTC seconds since 1970 (the criteria copy's times).
    pub now: f64,
    /// The local time's offset east of UTC, seconds (the face's solid
    /// stream stamps local time).
    pub utc_offset: i32,
    /// The application name the face's solid stream names.
    pub product: String,
}

/// The side's bit in a group, face and elevation-key word (`0x301` left,
/// `0x300` right; the keys' flag word carries it as bit 9).
const LEFT_WORD: i32 = 0x301;
const RIGHT_WORD: i32 = 0x300;
/// Edge flags of a feature line; the read mark (see the site writer).
const FEATURE_LINE_EDGE: i32 = 0x1_0030;
const READ_EDGE: i32 = 0x800;
/// The constant run after a single-face element's solid stream: its empty
/// element list, graph and the zero before its parent (every simple face
/// of the stages).
const FACE_TAIL: &str = "000000010000000000000000100000000100000001101001000000011001000000101010";
/// The graph gate before a container's graph.
const GATE: i32 = 0x8000_0001_u32 as i32;
/// The criteria keys a distance criteria's copy carries, in the
/// criteria's key order; the cut and fill slope formats without value.
const COPY_KEYS: [u16; 10] = [0x3120, 0x3121, 0x1008, 0x1010, 0x3100, 0x101F, 0x3004, 0x3110, 0x3122, 0x101E];
const NO_VALUE: u32 = 0x4000_0000;

/// Adds a grading by Grade to Distance from `g.feature_line` (see the
/// module) and returns the grading's handle.
pub fn add_grading_to_distance(doc: &mut CadDocument, g: &GradeToDistance) -> Result<Handle, DxfError> {
    if !(g.distance.is_finite() && g.distance > 0.0) {
        return Err(invalid("the distance must be above 0"));
    }
    if !(g.slope.is_finite() && g.slope != 0.0) {
        return Err(invalid("the slope must be a number other than 0"));
    }
    // The footprint and its site.
    let (container, edge) = match doc.get_entity(g.feature_line) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_FEATURE_LINE" => (
                Handle::new(a.feature_line_container().ok_or_else(|| invalid("the feature line names no site container"))?),
                a.feature_line_edge().ok_or_else(|| invalid("the feature line names no edge"))?,
            ),
            _ => return Err(invalid("the footprint is not a feature line")),
        },
        _ => return Err(invalid("the footprint is not a feature line")),
    };
    let c = object(doc, container).filter(|o| o.dxf_name == "AECC_FEATURE_STYLE").ok_or_else(|| invalid("the feature line's container is not a site container"))?.clone();
    let site = c.owner;
    let group = object(doc, g.group).filter(|o| o.dxf_name == "AECC_GRADING_GROUP").ok_or_else(|| invalid("the group is not a grading group"))?.clone();
    if group.typed_handles().first().map(|r| r.0) != Some(site.value()) {
        return Err(invalid("the grading group belongs to another site"));
    }
    if object(doc, g.style).is_none_or(|o| o.dxf_name != "AECC_GRADING_STYLE") {
        return Err(invalid("the style is not a grading style"));
    }
    let (source, body) = qualified_criteria(doc, g.criteria)?;
    let key = |id: u16| body.keys.iter().find(|(k, _)| k & 0xFFFF == u32::from(id)).map(|(_, v)| v.clone());
    if key(0x3001) != Some(KeyValue::Long(3)) || key(0x3004).is_none() || key(0x3122).is_none() || key(0x3121).is_none() {
        return Err(invalid("the criteria is not of the distance form the stages show (target 3, distance and slope keys)"));
    }
    // The container, its footprint edge and the new topology.
    let (data, start, end) = fields_of(&c).ok_or_else(|| invalid("the container's record is not one this crate reads"))?;
    let mut s = Container::parse(data, start, end).ok_or_else(|| invalid("the container's lists do not read"))?;
    let session = doc.civil_session_edges.contains(&(container.value(), edge));
    let new = s.grade(edge, g, session)?;
    // The handles, in the application's order: the copy, the daylight,
    // start and end feature lines, the grading.
    let copy = doc.allocate_handle();
    let lines = [doc.allocate_handle(), doc.allocate_handle(), doc.allocate_handle()];
    let grading = doc.allocate_handle();
    // The container's references.
    let refs = refs_of(&c).ok_or_else(|| invalid("the container's references do not read"))?;
    let refs = s.place_refs(doc, refs, &new, container, copy, g, lines, grading)?;
    let strings = c.decode().strings;
    let bits = s.write(&new, g);
    // The criteria copy and its criteria.
    write_copy(doc, &source, &body, copy, g)?;
    // The feature lines and the grading.
    let layer_handle = doc.layers.get(&g.layer).map(|l| l.handle).ok_or_else(|| invalid("the layer does not exist"))?;
    let space = doc.header.model_space_block_handle;
    let common = |handle: Handle| EntityCommon {
        handle,
        owner_handle: space,
        layer: g.layer.clone(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    for (h, e) in lines.iter().zip([new.daylight, new.start_edge, new.end_edge]) {
        write_feature_line(doc, common(*h), "", e, container, 0)?;
    }
    let (parcel, label_style) = sibling_refs(doc, site);
    let skeleton = GradingSkeleton {
        head_bits: face_skeleton().head_bits,
        k: 1,
        section_counters: vec![i16::try_from(new.face).ok().ok_or_else(|| invalid("the graph face id does not fit a short"))?],
        second_point: None,
        // The run: the footprint's edge and the group element (the second
        // stage tells the edge from the face element).
        run: [1, i16::try_from(edge).ok().ok_or_else(|| invalid("the footprint edge does not fit a short"))?, i16::try_from(new.group_element).ok().ok_or_else(|| invalid("the element id does not fit a short"))?],
        texts: vec![String::new(), String::new(), "<[67326721(2449)]> : <[67112990(2449)]>".into()],
    };
    write_grading(doc, common(grading), parcel, label_style, &skeleton, new.anchor)?;
    add_group_member(doc, g.group, grading)?;
    rewrite_object(doc, container, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    // The all-or-nothing backstop: the container reads back with the new
    // grading and its edges.
    let back = super::site::site_gradings(doc, container);
    if !back.iter().any(|x| x.grading == grading && x.daylight_edge == new.daylight && x.footprint_edge == edge) {
        return Err(invalid("the graded container does not read back with the new grading"));
    }
    Ok(grading)
}

/// The form a grading by Grade to Distance of a lone feature line was
/// made with, read back from the drawing (the inverse of
/// [`add_grading_to_distance`], whoever made it): its footprint, group,
/// criteria, cut style, side, distance and slope (its criteria copy's),
/// daylight ends and layer. `user`, `now`, `utc_offset` and `product` are
/// left empty for the caller. `None` when `grading` is not a site's
/// grading, or its footprint, group, criteria copy or keys do not read;
/// whether it is of that form at all is [`remove_grading_to_distance`]'s
/// check.
pub fn grade_to_distance_of(doc: &CadDocument, grading: Handle) -> Option<GradeToDistance> {
    let (container, site) = doc.objects.iter().filter(|(_, o)| matches!(o, ObjectType::Arch(a) if a.dxf_name == "AECC_FEATURE_STYLE")).find_map(|(h, _)| {
        super::site::site_gradings(doc, *h).into_iter().find(|x| x.grading == grading).map(|x| (*h, x))
    })?;
    let layer = match doc.get_entity(grading)? {
        EntityType::Extended(x) => x.common.layer.clone(),
        _ => return None,
    };
    let feature_line = doc.entities().find_map(|e| match e {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_FEATURE_LINE" && a.feature_line_container() == Some(container.value()) && a.feature_line_edge() == Some(site.footprint_edge) => Some(x.common.handle),
            _ => None,
        },
        _ => None,
    })?;
    let group = doc.objects.iter().find_map(|(h, o)| match o {
        ObjectType::Arch(a) if a.dxf_name == "AECC_GRADING_GROUP" && a.typed_handles().iter().any(|r| r.0 == grading.value()) => Some(*h),
        _ => None,
    })?;
    let c = object(doc, container)?;
    let (data, start, end) = fields_of(c)?;
    let parsed = Container::parse(data, start, end)?;
    let refs = refs_of(c)?;
    // The criteria copy: the second reference of the footprint's first
    // key (the references the keys take, in key order).
    let fp = parsed.edges.iter().find(|e| e.id == site.footprint_edge)?;
    let k0 = *fp.lists[0].first()?;
    let mut at = 0;
    for k in &parsed.keys {
        if k.key == k0 {
            break;
        }
        at += match k.form {
            22 => 2,
            24 => 1,
            _ => return None,
        };
    }
    let copy = object(doc, Handle::new(refs.get(at + 1)?.1)).filter(|o| o.dxf_name == "AECC_GRADING_CRITERIA")?;
    let (d, s0, e0) = fields_of(copy)?;
    let body = CriteriaBody::parse(d, s0, e0)?;
    let value = |id: u16| match body.keys.iter().find(|(k, _)| k & 0xFFFF == u32::from(id)) {
        Some((_, KeyValue::Double(v))) => Some(*v),
        _ => None,
    };
    let topology = c.topology()?;
    let points = |id: i32| topology.edge_ids.iter().position(|e| *e == id).map(|i| topology.edge_points(i));
    let (foot, day) = (points(site.footprint_edge)?, points(site.daylight_edge)?);
    let (a, b, d0, d1) = (foot.first()?, foot.last()?, day.first()?, day.last()?);
    let left = (b.x - a.x) * (d0.y - a.y) - (b.y - a.y) * (d0.x - a.x) > 0.0;
    Some(GradeToDistance {
        feature_line,
        group,
        criteria: copy.owner,
        style: site.cut_style,
        left,
        distance: value(0x3004)?,
        slope: value(0x3122)?,
        daylight: [[d0.x, d0.y, d0.z], [d1.x, d1.y, d1.z]],
        layer,
        user: String::new(),
        now: 0.0,
        utc_offset: 0,
        product: String::new(),
    })
}

/// Takes back a grading [`add_grading_to_distance`] wrote with `g`: the
/// container's keys, elements, nodes, edges and graph face go, the
/// footprint's edge and the island's entry return to their form before,
/// the list counters step back, the container's references, the three
/// feature lines, the grading (and its group membership) and the criteria
/// copy go, and the criteria no longer lists the copy.
///
/// The grading qualifies only as that form exactly: the container with the
/// grading taken back, graded again with `g`, must give the container's
/// lists and references as they are (the face's solid stream aside, which
/// carries its writing time), and nothing may have been added to the lists
/// after it. Refused, by name, otherwise, with the drawing unchanged.
pub fn remove_grading_to_distance(doc: &mut CadDocument, grading: Handle, g: &GradeToDistance) -> Result<(), DxfError> {
    let (container, edge) = match doc.get_entity(g.feature_line) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_FEATURE_LINE" => (
                Handle::new(a.feature_line_container().ok_or_else(|| invalid("the feature line names no site container"))?),
                a.feature_line_edge().ok_or_else(|| invalid("the feature line names no edge"))?,
            ),
            _ => return Err(invalid("the footprint is not a feature line")),
        },
        _ => return Err(invalid("the footprint is not a feature line")),
    };
    let site = super::site::site_gradings(doc, container)
        .into_iter()
        .find(|x| x.grading == grading)
        .ok_or_else(|| invalid("the footprint's site does not keep the grading"))?;
    if site.footprint_edge != edge {
        return Err(invalid("the grading does not grade this footprint"));
    }
    let c = object(doc, container).ok_or_else(|| invalid("the site container is gone"))?.clone();
    let (data, start, end) = fields_of(&c).ok_or_else(|| invalid("the container's record is not one this crate reads"))?;
    let before = Container::parse(data, start, end).ok_or_else(|| invalid("the container's lists do not read"))?;
    let refs = refs_of(&c).ok_or_else(|| invalid("the container's references do not read"))?;
    let fp = before.edges.iter().find(|e| e.id == edge).cloned().ok_or_else(|| invalid("the footprint's edge is gone"))?;
    let (Some(&[k0, k1]), Some(&[ge])) = (fp.lists[0].get(..2).filter(|_| fp.lists[0].len() == 2), fp.lists[1].get(..1).filter(|_| fp.lists[1].len() == 1)) else {
        return Err(invalid("the footprint's edge does not name two keys and one group"));
    };
    let first = fp.vertices.first().ok_or_else(|| invalid("the footprint's edge has no points"))?;
    let (face, outside) = if g.left { (first.left, first.right) } else { (first.right, first.left) };
    let daylight = before.edges.iter().find(|e| e.id == site.daylight_edge).ok_or_else(|| invalid("the daylight edge is gone"))?;
    let (start_node, end_node) = match daylight.vertices.as_slice() {
        [a, b] => (a.node, b.node),
        _ => return Err(invalid("the daylight edge is not two points")),
    };
    let ids = (k1 == k0 + 1 && start_node + 1 == end_node && site.start_edge == site.daylight_edge + 1 && site.end_edge == site.daylight_edge + 2)
        && (before.next_key, before.next_element, before.next_node, before.next_edge, before.next_face) == (k0 + 2, ge + 2, start_node + 2, site.daylight_edge + 3, face + 1);
    if !ids {
        return Err(invalid("the grading's ids are not the last the container gave (something was added after it)"));
    }
    // The container before the grading.
    let mut back = before.clone();
    let fe = ge + 1;
    let removed = [site.daylight_edge, site.start_edge, site.end_edge];
    back.keys.retain(|k| k.key != k0 && k.key != k1);
    back.elements.retain(|e| e.id != ge && e.id != fe);
    back.nodes.retain(|n| n.id != start_node && n.id != end_node);
    back.edges.retain(|e| !removed.contains(&e.id));
    back.faces.retain(|x| x.id != face);
    let node_ids: Vec<i32> = back.nodes.iter().map(|n| n.id).collect();
    for (i, n) in back.nodes.iter_mut().enumerate() {
        n.next = node_ids.get(i + 1).copied().unwrap_or(0);
    }
    let a = first.node;
    for e in &mut back.edges {
        if e.id == edge {
            e.vertices[0].left = outside;
            e.vertices[0].right = outside;
            e.vertices[0].flags &= !0x30;
            e.lists = Default::default();
        }
    }
    if !g.left {
        if let Some(island) = back.faces.iter_mut().find(|x| x.id == outside) {
            if let Some(l) = island.loops.iter_mut().find(|l| **l == (end_node, 0)) {
                *l = (a, 0);
            }
        }
    }
    (back.next_key, back.next_element, back.next_node, back.next_edge, back.next_face) = (k0, ge, start_node, site.daylight_edge, face);
    // The references before the grading: the keys' copy, the group block,
    // the new edges' feature lines and the graph face's grading go; the
    // face's four go from where grading again puts them.
    let mut key_at = 0;
    let mut key_refs = Vec::new();
    for k in &before.keys {
        let n = match k.form {
            22 => 2,
            24 => 1,
            _ => return Err(invalid("the container keeps an elevation key form whose references are not measured")),
        };
        if k.key == k0 || k.key == k1 {
            key_refs.extend([key_at, key_at + 1]);
        }
        key_at += n;
    }
    let copy = Handle::new(refs.get(key_refs[1]).map(|r| r.1).ok_or_else(|| invalid("the container's references are fewer than its keys take"))?);
    let tail = 2 * (before.edges.len() + before.faces.len());
    let elements_end = refs.len().checked_sub(tail).ok_or_else(|| invalid("the container's references are fewer than its lists take"))?;
    let mut drop: Vec<usize> = key_refs;
    let mut lines = Vec::new();
    for (i, e) in before.edges.iter().enumerate() {
        if removed.contains(&e.id) {
            drop.extend([elements_end + 2 * i, elements_end + 2 * i + 1]);
            lines.push((e.id, Handle::new(refs[elements_end + 2 * i].1)));
        }
    }
    for (i, x) in before.faces.iter().enumerate() {
        if x.id == face {
            let at = elements_end + 2 * before.edges.len() + 2 * i;
            drop.extend([at, at + 1]);
        }
    }
    let block = (key_at..elements_end.saturating_sub(5))
        .find(|&i| refs[i + 5].1 == grading.value() && refs[i + 4].1 == g.group.value() && refs[i + 1].1 == container.value())
        .ok_or_else(|| invalid("the container's references do not hold the grading's group block"))?;
    drop.extend(block..block + 6);
    lines.sort_by_key(|(e, _)| removed.iter().position(|r| r == e));
    let lines: Vec<Handle> = lines.into_iter().map(|(_, h)| h).collect();
    if lines.len() != 3 {
        return Err(invalid("the container does not reference the grading's three feature lines"));
    }
    let kept = |extra: &[usize]| -> Vec<Ref> { refs.iter().enumerate().filter(|(i, _)| !drop.contains(i) && !extra.contains(i)).map(|(_, r)| *r).collect() };
    let same = |x: &[Ref], y: &[Ref]| x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.1 == q.1 && p.0 == q.0);
    // The check: the container before, graded again, is the container now.
    let session = fp.flags & READ_EDGE == 0;
    let mut again = back.clone();
    let planned = again.grade(edge, g, session)?;
    let _: Vec<bool> = again.write(&planned, g);
    let prefix = {
        let mut o = Vec::new();
        head(&mut o, fe, 1, planned.word, [k0, k1, planned.daylight, edge, planned.start_edge, planned.end_edge, 1]);
        o.extend([false, false]);
        bs(&mut o, 2);
        o
    };
    let face_bits = |x: &Container| x.elements.iter().find(|e| e.id == fe).map(|e| e.bits.clone()).unwrap_or_default();
    let (was, now) = (face_bits(&before), face_bits(&again));
    let suffix = {
        let mut o: Vec<bool> = FACE_TAIL.chars().map(|c| c == '1').collect();
        bl(&mut o, ge);
        bl(&mut o, 0);
        bl(&mut o, 0);
        bd(&mut o, 0.0);
        bd(&mut o, planned.length);
        o
    };
    let face_same = [&was, &now].iter().all(|v| v.len() > prefix.len() + suffix.len() && v.starts_with(&prefix) && v.ends_with(&suffix));
    let lists_same = again.keys == before.keys
        && again.nodes == before.nodes
        // An edge written this session (its last point's 0x8 mark, no read
        // mark) takes the read marks once a later grading is written: a
        // grading taken back after a later one finds its own edges so.
        && again.edges.iter().map(read_marked).eq(before.edges.iter().map(read_marked))
        && again.faces == before.faces
        && again.elements.len() == before.elements.len()
        && again.elements.iter().zip(&before.elements).all(|(p, q)| p.id == q.id && (p.id == fe || p == q));
    if !(lists_same && face_same) {
        return Err(invalid("the container is not the form this writer grades (graded again, its lists differ)"));
    }
    // The face's four references: where grading again puts them.
    let mut found = None;
    for i in key_at..elements_end.saturating_sub(3) {
        if drop.contains(&i) || !(i..i + 4).all(|k| refs[k].1 == container.value() && !drop.contains(&k)) {
            continue;
        }
        let without = kept(&[i, i + 1, i + 2, i + 3]);
        let placed = again.place_refs(doc, without.clone(), &planned, container, copy, g, [lines[0], lines[1], lines[2]], grading)?;
        if same(&placed, &refs) {
            found = Some(without);
            break;
        }
    }
    let refs_back = found.ok_or_else(|| invalid("the container's references are not the ones this writer places"))?;
    // The criteria copy and its criteria.
    let copied = object(doc, copy).filter(|o| o.dxf_name == "AECC_GRADING_CRITERIA").ok_or_else(|| invalid("the keys' criteria copy is not a criteria"))?.clone();
    let source = object(doc, copied.owner).filter(|o| o.dxf_name == "AECC_GRADING_CRITERIA").ok_or_else(|| invalid("the copy's criteria is gone"))?.clone();
    let (d, s0, e0) = fields_of(&copied).ok_or_else(|| invalid("the criteria copy does not read"))?;
    let copy_id = CriteriaBody::parse(d, s0, e0).ok_or_else(|| invalid("the criteria copy does not read"))?.head;
    let (d, s0, e0) = fields_of(&source).ok_or_else(|| invalid("the criteria does not read"))?;
    let mut body = CriteriaBody::parse(d, s0, e0).ok_or_else(|| invalid("the criteria does not read"))?;
    body.first.retain(|v| *v != copy_id);
    let mut source_refs = refs_of(&source).ok_or_else(|| invalid("the criteria's references do not read"))?;
    source_refs.retain(|r| r.1 != copy.value());
    let mut strings = source.decode().strings;
    let name = copied.decode().strings.first().cloned().unwrap_or_default();
    if let Some(i) = strings.iter().skip(2).position(|t| *t == name) {
        strings.remove(i + 2);
    }
    // The changes: the grading and its membership first (refused whole),
    // then the rest.
    super::grading_edit::remove_grading(doc, grading)?;
    for h in lines {
        doc.remove_entity(h);
    }
    doc.objects.remove(&copy);
    rewrite_object(doc, source.handle, |w| body.write(w), Body { refs: source_refs, strings })?;
    let bits = back.emit();
    let strings = c.decode().strings;
    rewrite_object(doc, container, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs: refs_back, strings })
}

/// The site and label style a grading of `site` already points at
/// (the stages' new grading carries its siblings'); null both when none
/// does, as the verified minimal grading writes them.
fn sibling_refs(doc: &CadDocument, site: Handle) -> (Handle, Handle) {
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Arch(a) = &x.data {
                let r = a.typed_handles();
                if a.dxf_name == "AECC_GRADING" && r.len() == 6 && r[1].0 == site.value() && r[4].0 != 0 {
                    return (site, Handle::new(r[4].0));
                }
            }
        }
    }
    (Handle::NULL, Handle::NULL)
}

/// The criteria copy at `copy` and the criteria's record listing it.
fn write_copy(doc: &mut CadDocument, source: &crate::classes::arch::ArchObject, body: &CriteriaBody, copy: Handle, g: &GradeToDistance) -> Result<(), DxfError> {
    // The copy's id: a derived id no criteria uses yet.
    let mut top = 0_i32;
    let mut names = 0_u64;
    #[expect(clippy::iter_over_hash_type, reason = "the highest id and a count, whatever the order")]
    for o in doc.objects.values() {
        if let ObjectType::Arch(a) = o {
            if a.dxf_name == "AECC_GRADING_CRITERIA" {
                if let Some((d, s, e)) = fields_of(a) {
                    if let Some(b) = CriteriaBody::parse(d, s, e) {
                        top = top.max(b.head & 0x7FFF_FFFF);
                        for v in b.first {
                            top = top.max(v & 0x7FFF_FFFF);
                        }
                    }
                }
                for t in a.decode().strings {
                    names = names.max(t.parse::<u64>().unwrap_or(0));
                }
            }
        }
    }
    let id = (top + 1) | i32::MIN;
    let name = (names + 1).to_string();
    let stamp = ((g.now + 11_644_473_600.0) * 1.0e7).round() as u64;
    let mut keys = Vec::new();
    for want in COPY_KEYS {
        let Some((k, v)) = body.keys.iter().find(|(k, _)| k & 0xFFFF == u32::from(want)) else {
            return Err(invalid("the criteria lacks a key its copy carries"));
        };
        let value = match want {
            0x3100 | 0x3110 => {
                keys.push((k | NO_VALUE, KeyValue::None));
                continue;
            }
            0x3121 | 0x3122 => KeyValue::Double(g.slope),
            0x3004 => KeyValue::Double(g.distance),
            0x101E | 0x101F => KeyValue::Raw(stamp),
            _ => v.clone(),
        };
        keys.push((*k, value));
    }
    let copied = CriteriaBody { head: id, first: Vec::new(), second: Vec::new(), tail_bit: body.tail_bit, tail: body.tail.clone(), keys };
    put_object(doc, "AECC_GRADING_CRITERIA", copy, source.handle, Vec::new(), |w| copied.write(w), Body {
        refs: vec![soft_pointer(0)],
        strings: vec![name.clone(), String::new(), g.user.clone(), g.user.clone()],
    })?;
    // The criteria: the copy first in its derived ids, references and
    // names; the typed distance and slope its own (the stages' criteria
    // keep the last typed values).
    let mut b = body.clone();
    b.set_value_keys(&[0x3004], g.distance);
    b.set_value_keys(&[0x3121, 0x3122], g.slope);
    b.first.insert(0, id);
    let mut refs = refs_of(source).ok_or_else(|| invalid("the criteria's references do not read"))?;
    refs.insert(0, soft_owner(copy.value()));
    let mut strings = source.decode().strings;
    if strings.len() < 2 {
        return Err(invalid("the criteria's names do not read"));
    }
    strings.insert(2, name);
    rewrite_object(doc, source.handle, |w| b.write(w), Body { refs, strings })
}

/// `e` with the read marks a written edge takes (see `Container::grade`).
fn read_marked(e: &Edge) -> Edge {
    let mut e = e.clone();
    e.flags |= READ_EDGE;
    if let Some(last) = e.vertices.last_mut() {
        last.flags &= !8;
    }
    e
}

/// Adds `grading` to `group`'s members: the inverse of the member delete
/// ([`super::grading_edit::remove_grading`]) — a `42 hh ll` chunk at the
/// end of the handle stream, and the count word (`b + 8 × members`) moved
/// out of byte 12 into byte 13 (`0x50` → `48 08` on the stages).
///
/// A group with members (the short form: byte 12 `0x48`, the count word
/// at byte 13) takes the new member's chunk right after its last
/// member's, before the references that follow the members (its surface
/// and the like), and the count word grows by eight (measured on three
/// gradings added one by one to a group of six members with a surface:
/// `36` → `3e` → `46` → `4e`, each new member after the one before).
///
/// A group without gradings takes its first member's chunk right after its
/// site's, before the references that follow (measured: a group made with
/// its surface, `54` and `42 71 bf 42 73 bc`, with its first grading
/// `48 0c` and `42 71 bf 42 73 c1 42 73 bc`).
fn add_group_member(doc: &mut CadDocument, group: Handle, grading: Handle) -> Result<(), DxfError> {
    let value = grading.value();
    if value > 0xFFFF {
        return Err(invalid("the grading's handle does not fit the 24-bit reference form a group lists"));
    }
    let Some(ObjectType::Arch(a)) = doc.objects.get(&group) else {
        return Err(invalid("the group's record was not found"));
    };
    let mut raw = a.raw_dwg_data.clone().ok_or_else(|| invalid("the group's record carries no raw bytes"))?;
    let members: Vec<u64> = a.typed_handles().into_iter().map(|r| r.0).filter(|v| matches!(doc.get_entity(Handle::new(*v)), Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Arch(d) if d.dxf_name == "AECC_GRADING"))).collect();
    if let Some(&last) = members.last() {
        let handle_bits = usize::try_from(a.raw_dwg_handle_bits).ok().filter(|b| b % 24 == 0 && *b >= 24 && b / 8 <= raw.len()).ok_or_else(|| invalid("the group's handle stream is not 24-bit reference chunks"))?;
        if raw.len() < 14 || raw[12] != 0x48 || raw[13] > 0xFF - 8 {
            return Err(invalid("the group's record is not the short form with members the stages show"));
        }
        let tail = raw.len() - handle_bits / 8;
        let chunk = (0..handle_bits / 24).map(|k| tail + k * 3).filter(|&at| raw[at] == 0x42 && u64::from(raw[at + 1]) << 8 | u64::from(raw[at + 2]) == last).last().ok_or_else(|| invalid("the group's handle stream does not hold its last member as a 24-bit chunk"))?;
        raw[13] += 8;
        raw.splice(chunk + 3..chunk + 3, [0x42, (value >> 8) as u8, value as u8]);
        let mut expected: Vec<u64> = a.typed_handles().into_iter().map(|r| r.0).collect();
        let at = expected.iter().rposition(|v| *v == last).unwrap_or(expected.len() - 1);
        expected.insert(at + 1, value);
        let Some(ObjectType::Arch(a)) = doc.objects.get_mut(&group) else {
            return Err(invalid("the group is not in the drawing"));
        };
        a.raw_dwg_data = Some(raw);
        a.raw_dwg_handle_bits += 24;
        let back: Vec<u64> = object(doc, group).map(|a| a.typed_handles()).unwrap_or_default().into_iter().map(|r| r.0).collect();
        if back != expected {
            return Err(invalid("the group does not read back with the new member after its last"));
        }
        return Ok(());
    }
    let mut expected: Vec<u64> = a.typed_handles().into_iter().map(|r| r.0).collect();
    let site = *expected.first().ok_or_else(|| invalid("the group lists no site"))?;
    let (_, s, e) = fields_of(a).ok_or_else(|| invalid("the group's record is not one this crate reads"))?;
    let handle_bits = usize::try_from(a.raw_dwg_handle_bits).ok().filter(|b| b % 24 == 0 && *b >= 24 && b / 8 <= raw.len()).ok_or_else(|| invalid("the group's handle stream is not 24-bit reference chunks"))?;
    if raw.len() < 14 || e - s != 195 - 18 || raw[12] < 0x48 {
        return Err(invalid("the group's record is not the empty form the stages show"));
    }
    let tail = raw.len() - handle_bits / 8;
    let chunk = (0..handle_bits / 24).map(|k| tail + k * 3).find(|&at| raw[at] == 0x42 && u64::from(raw[at + 1]) << 8 | u64::from(raw[at + 2]) == site).ok_or_else(|| invalid("the group's handle stream does not hold its site as a 24-bit chunk"))?;
    let count = raw[12] - 0x48;
    raw.splice(chunk + 3..chunk + 3, [0x42, (value >> 8) as u8, value as u8]);
    raw[12] = 0x48;
    raw.insert(13, count);
    expected.insert(1, value);
    let Some(ObjectType::Arch(a)) = doc.objects.get_mut(&group) else {
        return Err(invalid("the group is not in the drawing"));
    };
    a.raw_dwg_data = Some(raw);
    a.raw_dwg_handle_bits += 24;
    let back: Vec<u64> = object(doc, group).map(|a| a.typed_handles()).unwrap_or_default().into_iter().map(|r| r.0).collect();
    if back != expected {
        return Err(invalid("the group does not read back with the new member after its site"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The container's lists
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
struct KeyEntry {
    key: i32,
    form: i32,
    bits: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq)]
struct Element {
    id: i32,
    kind: i32,
    bits: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq)]
struct Node {
    id: i32,
    x: f64,
    y: f64,
    z: f64,
    next: i32,
}

#[derive(Debug, Clone, PartialEq)]
struct Vertex {
    kind: i32,
    flags: i32,
    node: i32,
    left: i32,
    right: i32,
    bulge: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
struct Edge {
    id: i32,
    flags: i32,
    vertices: Vec<Vertex>,
    lists: [Vec<i32>; 4],
}

#[derive(Debug, Clone, PartialEq)]
struct Face {
    id: i32,
    id2: i32,
    flags: i32,
    loops: Vec<(i32, i32)>,
}

/// A site container read into its lists; everything else carried as bits.
#[derive(Debug, Clone)]
struct Container {
    head: Vec<bool>,
    next_key: i32,
    keys: Vec<KeyEntry>,
    next_element: i32,
    elements: Vec<Element>,
    next_node: i32,
    nodes: Vec<Node>,
    next_edge: i32,
    edges: Vec<Edge>,
    next_face: i32,
    faces: Vec<Face>,
    rest: Vec<bool>,
}

/// What the grading adds (ids, geometry) once planned.
struct Graded {
    keys: [i32; 2],
    group_element: i32,
    face_element: i32,
    daylight: i32,
    start_edge: i32,
    end_edge: i32,
    face: i32,
    footprint: i32,
    word: i32,
    corners: [[f64; 3]; 4],
    length: f64,
    anchor: [f64; 3],
}

fn take(data: &[u8], from: usize, to: usize) -> Vec<bool> {
    (from..to).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect()
}

impl Container {
    fn parse(data: &[u8], start: usize, end: usize) -> Option<Self> {
        let mut b = Bits::new(data, start, end);
        b.bit_long()?;
        (b.bit_long()? == 0 && b.bit_long()? == 0 && b.bit_long()? == 32).then_some(())?;
        b.skip(7)?;
        let head = take(data, start, b.pos);
        let next_key = b.bit_long()?;
        let mut keys = Vec::new();
        for _ in 0..b.bit_long()? {
            let at = b.pos;
            let key = b.bit_long()?;
            let form = b.bit_long()?;
            if form != 25 {
                b.bit_double()?;
                b.skip(17)?;
                (b.bit_long()? == key && b.bit_long()? == 0 && b.bit_long()? == 0).then_some(())?;
                if form == 21 {
                    b.bit_double()?;
                    b.bit()?;
                    b.bit_long()?;
                }
            }
            keys.push(KeyEntry { key, form, bits: take(data, at, b.pos) });
        }
        let next_element = b.bit_long()?;
        let mut elements = Vec::new();
        let mut pos = {
            let n = b.bit_long()?;
            let mut pos = b.pos;
            for _ in 0..n {
                let after = element(data, pos, end)?;
                let mut h = Bits::new(data, pos, after);
                let id = h.bit_long()?;
                let kind = h.bit_long()?;
                elements.push(Element { id, kind, bits: take(data, pos, after) });
                pos = after;
            }
            pos
        };
        let mut b = Bits::new(data, pos, end);
        (b.bit_long()? == GATE).then_some(())?;
        let next_node = b.bit_long()?;
        let n = b.bit_long()?;
        let mut id = b.bit_long()?;
        let mut nodes = Vec::new();
        for _ in 0..n {
            let (x, y, z) = (b.bit_double()?, b.bit_double()?, b.bit_double()?);
            (b.bits_value(3)? == 0b010).then_some(())?;
            let next = b.bit_long()?;
            nodes.push(Node { id, x, y, z, next });
            id = next;
        }
        let next_edge = b.bit_long()?;
        let mut edges = Vec::new();
        for _ in 0..b.bit_long()? {
            // A vacant slot's references are not measured.
            (b.bit_long()? == 0).then_some(())?;
            let id = b.bit_long()?;
            let flags = b.bit_long()?;
            let n = b.bit_long()?;
            (b.bit_long()? == 0).then_some(())?;
            let mut vertices = Vec::new();
            for _ in 0..n {
                let (kind, flags, node, left, right) = (b.bit_long()?, b.bit_long()?, b.bit_long()?, b.bit_long()?, b.bit_long()?);
                let bulge = if kind == 1 {
                    let v = b.bit_double()?;
                    (b.bit_long()? == 0).then_some(())?;
                    Some(v)
                } else {
                    None
                };
                vertices.push(Vertex { kind, flags, node, left, right, bulge });
            }
            let mut lists: [Vec<i32>; 4] = Default::default();
            for l in &mut lists {
                for _ in 0..b.bit_long()? {
                    l.push(b.bit_long()?);
                }
            }
            edges.push(Edge { id, flags, vertices, lists });
        }
        let next_face = b.bit_long()?;
        let mut faces = Vec::new();
        for _ in 0..b.bit_long()? {
            let (id, id2, flags) = (b.bit_long()?, b.bit_long()?, b.bit_long()?);
            let mut loops = Vec::new();
            for _ in 0..b.bit_long()? {
                loops.push((b.bit_long()?, b.bit_long()?));
            }
            faces.push(Face { id, id2, flags, loops });
        }
        pos = b.pos;
        let rest = take(data, pos, end);
        let s = Container { head, next_key, keys, next_element, elements, next_node, nodes, next_edge, edges, next_face, faces, rest };
        // The all-or-nothing qualifier: the read lists write back to the
        // record's own bits.
        (s.emit() == take(data, start, end)).then_some(s)
    }

    fn emit(&self) -> Vec<bool> {
        let mut o = self.head.clone();
        bl(&mut o, self.next_key);
        bl(&mut o, self.keys.len() as i32);
        for k in &self.keys {
            o.extend(&k.bits);
        }
        bl(&mut o, self.next_element);
        bl(&mut o, self.elements.len() as i32);
        for e in &self.elements {
            o.extend(&e.bits);
        }
        bl(&mut o, GATE);
        bl(&mut o, self.next_node);
        bl(&mut o, self.nodes.len() as i32);
        bl(&mut o, self.nodes.first().map_or(0, |n| n.id));
        for n in &self.nodes {
            bd(&mut o, n.x);
            bd(&mut o, n.y);
            bd(&mut o, n.z);
            o.extend([false, true, false]);
            bl(&mut o, n.next);
        }
        bl(&mut o, self.next_edge);
        bl(&mut o, self.edges.len() as i32);
        for e in &self.edges {
            bl(&mut o, 0);
            bl(&mut o, e.id);
            bl(&mut o, e.flags);
            bl(&mut o, e.vertices.len() as i32);
            bl(&mut o, 0);
            for v in &e.vertices {
                for x in [v.kind, v.flags, v.node, v.left, v.right] {
                    bl(&mut o, x);
                }
                if let Some(b) = v.bulge {
                    bd(&mut o, b);
                    bl(&mut o, 0);
                }
            }
            for l in &e.lists {
                bl(&mut o, l.len() as i32);
                for x in l {
                    bl(&mut o, *x);
                }
            }
        }
        bl(&mut o, self.next_face);
        bl(&mut o, self.faces.len() as i32);
        for f in &self.faces {
            for x in [f.id, f.id2, f.flags, f.loops.len() as i32] {
                bl(&mut o, x);
            }
            for (a, b) in &f.loops {
                bl(&mut o, *a);
                bl(&mut o, *b);
            }
        }
        o.extend(&self.rest);
        o
    }

    /// Plans the grading of `edge` and applies it to the lists, all but the
    /// new elements' bits (written by [`Container::write`]).
    fn grade(&mut self, edge: i32, g: &GradeToDistance, session: bool) -> Result<Graded, DxfError> {
        let at = self.edges.iter().position(|e| e.id == edge).ok_or_else(|| invalid("the container keeps no edge of the feature line"))?;
        let fp = self.edges[at].clone();
        let outside = fp.vertices.first().map_or(0, |v| v.left);
        let lone = fp.vertices.len() == 2
            && fp.vertices[0].kind == 0
            && fp.vertices[1].kind == 2
            && fp.vertices[0].left == fp.vertices[0].right
            && fp.flags & !READ_EDGE == FEATURE_LINE_EDGE
            // The 0x30 marks: set on a feature line drawn or touched in the
            // session that saved it too, not only on a graded one.
            && fp.vertices[0].flags & !0x30 == 0x82
            && fp.lists.iter().all(|l| l.is_empty());
        if !lone {
            return Err(invalid("the footprint is not a lone straight two-point feature line (the stages' form)"));
        }
        let (a, b) = (fp.vertices[0].node, fp.vertices[1].node);
        let shared = self.edges.iter().filter(|e| e.id != edge).any(|e| e.vertices.iter().any(|v| v.node == a || v.node == b));
        if shared {
            return Err(invalid("the footprint's ends meet other edges (the stages grade a free feature line)"));
        }
        let node = |id: i32| self.nodes.iter().find(|n| n.id == id).cloned();
        let (na, nb) = (node(a).ok_or_else(|| invalid("a footprint node is missing"))?, node(b).ok_or_else(|| invalid("a footprint node is missing"))?);
        if na.z != nb.z {
            return Err(invalid("the footprint is not level (the stages grade a level feature line)"));
        }
        let (dx, dy) = (nb.x - na.x, nb.y - na.y);
        let length = dx.hypot(dy);
        if length <= 0.0 {
            return Err(invalid("the footprint has no length"));
        }
        // The daylight, as the caller solved it: `d` across from the
        // footprint's start, `c` across from its end.
        let [d, c] = g.daylight;
        if !d.iter().chain(c.iter()).all(|v| v.is_finite()) || (d[0] == c[0] && d[1] == c[1]) {
            return Err(invalid("the daylight's ends must be two distinct finite points"));
        }
        let corners = [[na.x, na.y, na.z], [nb.x, nb.y, nb.z], c, d];
        let centre = [
            (corners[0][0] + corners[1][0] + corners[2][0] + corners[3][0]) / 4.0,
            (corners[0][1] + corners[1][1] + corners[2][1] + corners[3][1]) / 4.0,
            (corners[0][2] + corners[1][2] + corners[2][2] + corners[3][2]) / 4.0,
        ];
        let graded = Graded {
            keys: [self.next_key, self.next_key + 1],
            group_element: self.next_element,
            face_element: self.next_element + 1,
            daylight: self.next_edge,
            start_edge: self.next_edge + 1,
            end_edge: self.next_edge + 2,
            face: self.next_face,
            footprint: edge,
            word: if g.left { LEFT_WORD } else { RIGHT_WORD },
            corners,
            length,
            anchor: [centre[0], centre[1], (na.z + centre[2]) / 2.0],
        };
        let (start_node, end_node) = (self.next_node, self.next_node + 1);
        // The keys: the footprint's start and end.
        let mut new_keys = Vec::new();
        for (key, index) in graded.keys.iter().zip([0.0, 1.0]) {
            let mut o = Vec::new();
            bl(&mut o, *key);
            bl(&mut o, 22);
            bd(&mut o, index);
            // The flag word: the side at bit 9 (17 bits, measured).
            o.extend("100000000".chars().map(|c| c == '1'));
            o.push(g.left);
            o.extend("0101010".chars().map(|c| c == '1'));
            bl(&mut o, *key);
            bl(&mut o, 0);
            bl(&mut o, 0);
            new_keys.push(KeyEntry { key: *key, form: 22, bits: o });
        }
        self.next_key += 2;
        insert_hashed(&mut self.keys, new_keys, |k| k.key)?;
        // The elements (bits written later; placeholders keep the order).
        let new_elements = vec![
            Element { id: graded.group_element, kind: 2, bits: Vec::new() },
            Element { id: graded.face_element, kind: 1, bits: Vec::new() },
        ];
        self.next_element += 2;
        insert_hashed(&mut self.elements, new_elements, |e| e.id)?;
        // The nodes.
        let new_nodes = vec![
            Node { id: start_node, x: d[0], y: d[1], z: d[2], next: 0 },
            Node { id: end_node, x: c[0], y: c[1], z: c[2], next: 0 },
        ];
        self.next_node += 2;
        insert_hashed(&mut self.nodes, new_nodes, |n| n.id)?;
        let ids: Vec<i32> = self.nodes.iter().map(|n| n.id).collect();
        for (i, n) in self.nodes.iter_mut().enumerate() {
            n.next = ids.get(i + 1).copied().unwrap_or(0);
        }
        // The edges: the footprint's sides, keys, group and marks; read
        // edges take the read marks; the new edges.
        let (f, o) = (graded.face, outside);
        let sides = |into_face_on_left: bool| if into_face_on_left { (f, o) } else { (o, f) };
        for e in &mut self.edges {
            if e.flags & READ_EDGE == 0 && !(session && e.id == edge) {
                e.flags |= READ_EDGE;
                if let Some(last) = e.vertices.last_mut() {
                    last.flags &= !8;
                }
            }
            if e.id == edge {
                let (l, r) = sides(g.left);
                e.vertices[0].left = l;
                e.vertices[0].right = r;
                e.vertices[0].flags |= 0x30;
                e.lists[0] = graded.keys.to_vec();
                e.lists[1] = vec![graded.group_element];
            }
        }
        let new_edge = |id: i32, from: i32, to: i32, first: i32, face_left: bool| {
            let (l, r) = sides(face_left);
            Edge {
                id,
                flags: FEATURE_LINE_EDGE,
                vertices: vec![
                    Vertex { kind: 0, flags: first, node: from, left: l, right: r, bulge: None },
                    Vertex { kind: 2, flags: 0xA, node: to, left: 0, right: 0, bulge: None },
                ],
                lists: [Vec::new(), Vec::new(), vec![graded.face_element], Vec::new()],
            }
        };
        let new_edges = vec![
            new_edge(graded.daylight, start_node, end_node, 0xB2, !g.left),
            new_edge(graded.start_edge, a, start_node, 0x32, !g.left),
            new_edge(graded.end_edge, b, end_node, 0x22, g.left),
        ];
        self.next_edge += 3;
        insert_hashed(&mut self.edges, new_edges, |e| e.id)?;
        // The faces: the new one, and the island's entry on the right side.
        let entry = if g.left { (end_node, 1) } else { (b, 1) };
        if !g.left {
            let island = self.faces.iter_mut().find(|x| x.id == outside).ok_or_else(|| invalid("the footprint's face is missing"))?;
            let at = island.loops.iter().position(|l| *l == (a, 0)).ok_or_else(|| invalid("the footprint's face does not enter at its start (the stages' island form)"))?;
            island.loops[at] = (end_node, 0);
        }
        let new_faces = vec![Face { id: graded.face, id2: graded.face, flags: 0xE, loops: vec![entry] }];
        self.next_face += 1;
        insert_hashed(&mut self.faces, new_faces, |x| x.id)?;
        Ok(graded)
    }

    /// The container's bits with the new elements written.
    fn write(&mut self, n: &Graded, g: &GradeToDistance) -> Vec<bool> {
        let [k0, k1] = n.keys;
        let footprint = n.footprint;
        // The footprint edge stands in the group's and face's fourth word.
        let mut group = Vec::new();
        head(&mut group, n.group_element, 2, n.word, [k0, k1, 0, footprint, 0, 0, n.face_element]);
        let mut face = Vec::new();
        head(&mut face, n.face_element, 1, n.word, [k0, k1, n.daylight, footprint, n.start_edge, n.end_edge, 1]);
        face.extend([false, false]);
        bs(&mut face, 2);
        for byte in face_solid(n, g) {
            for i in (0..8).rev() {
                face.push(byte >> i & 1 == 1);
            }
        }
        face.extend(FACE_TAIL.chars().map(|c| c == '1'));
        bl(&mut face, n.group_element);
        bl(&mut face, 0);
        bl(&mut face, 0);
        bd(&mut face, 0.0);
        bd(&mut face, n.length);
        for e in &mut self.elements {
            if e.id == n.group_element {
                e.bits = group.clone();
            } else if e.id == n.face_element {
                e.bits = face.clone();
            }
        }
        self.emit()
    }

    /// The container's references with the grading's: see the module.
    #[expect(clippy::too_many_arguments, reason = "one argument per record the references name")]
    fn place_refs(&self, doc: &CadDocument, refs: Vec<Ref>, n: &Graded, container: Handle, copy: Handle, g: &GradeToDistance, lines: [Handle; 3], grading: Handle) -> Result<Vec<Ref>, DxfError> {
        let soft = |h: u64| Ref(DwgReferenceType::SoftPointer, h);
        let hard = |h: u64| Ref(DwgReferenceType::HardPointer, h);
        let is_new_key = |k: i32| n.keys.contains(&k);
        let is_new_element = |e: i32| e == n.group_element || e == n.face_element;
        // The old lists' reference counts.
        let mut key_refs = 0;
        for k in self.keys.iter().filter(|k| !is_new_key(k.key)) {
            key_refs += match k.form {
                22 => 2,
                24 => 1,
                _ => return Err(invalid("the container keeps an elevation key form whose references are not measured")),
            };
        }
        let old_edges = self.edges.len() - 3;
        let old_faces = self.faces.len() - 1;
        let tail = 2 * (old_edges + old_faces);
        if refs.len() < key_refs + tail {
            return Err(invalid("the container's references are fewer than its lists take"));
        }
        let elements_end = refs.len() - tail;
        // The groups' blocks in the element references: style, fill style
        // or null, group, grading (see `site_gradings`), two before.
        let is = |h: u64, name: &str| object(doc, Handle::new(h)).is_some_and(|o| o.dxf_name == name);
        let grading_entity = |h: u64| matches!(doc.get_entity(Handle::new(h)), Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_GRADING"));
        let blocks: Vec<usize> = (key_refs + 2..elements_end.saturating_sub(3))
            .filter(|&i| is(refs[i].1, "AECC_GRADING_STYLE") && (refs[i + 1].1 == 0 || is(refs[i + 1].1, "AECC_GRADING_STYLE")) && is(refs[i + 2].1, "AECC_GRADING_GROUP") && grading_entity(refs[i + 3].1))
            .map(|i| i - 2)
            .collect();
        let old_groups: Vec<i32> = self.elements.iter().filter(|e| e.kind == 2 && !is_new_element(e.id)).map(|e| e.id).collect();
        if blocks.len() != old_groups.len() {
            return Err(invalid("the container's group references do not match its groups"));
        }
        let block_of = |id: i32| old_groups.iter().position(|x| *x == id).map(|i| blocks[i]);
        // Where a new element's references go: after the group before it,
        // or before the group after it (or the list's ends).
        let order: Vec<i32> = self.elements.iter().map(|e| e.id).collect();
        let place = |id: i32, placed: &[(i32, usize)]| -> Result<usize, DxfError> {
            let i = order.iter().position(|x| *x == id).unwrap();
            let kind = |x: i32| self.elements.iter().find(|e| e.id == x).map_or(0, |e| e.kind);
            match i.checked_sub(1).map(|j| order[j]) {
                None => return Ok(key_refs),
                Some(p) if kind(p) == 2 => {
                    if let Some(at) = block_of(p) {
                        return Ok(at + 6);
                    }
                    if let Some((_, at)) = placed.iter().find(|x| x.0 == p) {
                        return Ok(*at);
                    }
                }
                _ => {}
            }
            match order.get(i + 1) {
                None => Ok(elements_end),
                Some(&q) if kind(q) == 2 && block_of(q).is_some() => Ok(block_of(q).unwrap()),
                _ => Err(invalid("a new element's references cannot be placed by its neighbours in the container's list")),
            }
        };
        let mut inserts: Vec<(usize, usize, Vec<Ref>)> = Vec::new();
        // Keys: after the references of the keys before them.
        let mut at = 0;
        for (i, k) in self.keys.iter().enumerate() {
            if is_new_key(k.key) {
                inserts.push((at, i, vec![hard(0), hard(copy.value())]));
            } else {
                at += if k.form == 22 { 2 } else { 1 };
            }
        }
        let group_at = place(n.group_element, &[])?;
        let face_at = place(n.face_element, &[(n.group_element, group_at)])?;
        let gi = order.iter().position(|x| *x == n.group_element).unwrap();
        let fi = order.iter().position(|x| *x == n.face_element).unwrap();
        inserts.push((group_at, 1000 + gi, vec![soft(0), soft(container.value()), hard(g.style.value()), hard(0), hard(g.group.value()), hard(grading.value())]));
        inserts.push((face_at, 1000 + fi, vec![soft(container.value()); 4]));
        // Edges and graph faces: two each, in list order.
        let mut at = elements_end;
        for (i, e) in self.edges.iter().enumerate() {
            let line = [n.daylight, n.start_edge, n.end_edge].iter().position(|x| *x == e.id);
            match line {
                Some(k) => inserts.push((at, 2000 + i, vec![soft(lines[k].value()), soft(0)])),
                None => at += 2,
            }
        }
        for (i, f) in self.faces.iter().enumerate() {
            if f.id == n.face {
                inserts.push((at, 3000 + i, vec![soft(0), soft(grading.value())]));
            } else {
                at += 2;
            }
        }
        inserts.sort_by_key(|x| (x.0, x.1));
        let mut out = Vec::with_capacity(refs.len() + 20);
        let mut next = inserts.into_iter().peekable();
        for (i, r) in refs.into_iter().enumerate() {
            while next.peek().is_some_and(|x| x.0 == i) {
                out.extend(next.next().unwrap().2);
            }
            out.push(r);
        }
        for x in next {
            out.extend(x.2);
        }
        Ok(out)
    }
}

/// A group's or face's head: `BL id, BL kind, BL id, BL word, BD 0, 7 BL`.
fn head(o: &mut Vec<bool>, id: i32, kind: i32, word: i32, words: [i32; 7]) {
    for x in [id, kind, id, word] {
        bl(o, x);
    }
    bd(o, 0.0);
    for x in words {
        bl(o, x);
    }
}

/// Inserts `new` (ids above every listed one) into a list in the
/// container's hash order (see the site writer's `hash_order`): each at
/// the end of its bucket. A list the new count would order anew is
/// refused.
fn insert_hashed<T>(list: &mut Vec<T>, new: Vec<T>, id: impl Fn(&T) -> i32) -> Result<(), DxfError> {
    let count = list.len() + new.len();
    let mut buckets = 8;
    while count > 8 * buckets {
        buckets += 1;
    }
    let level = 1 << buckets.ilog2();
    let split = (buckets - level) as i32;
    let level = level as i32;
    let bucket = |key: i32| {
        let b = key.rem_euclid(level);
        if b < split { key.rem_euclid(2 * level) } else { b }
    };
    if list.windows(2).any(|w| bucket(id(&w[0])) > bucket(id(&w[1]))) {
        return Err(invalid("the container's list would be ordered anew at its new size (not measured)"));
    }
    for x in new {
        let b = bucket(id(&x));
        let at = list.iter().position(|y| bucket(id(y)) > b).unwrap_or(list.len());
        list.insert(at, x);
    }
    Ok(())
}

/// The face's solid: one plane face bounded by the footprint, the end
/// projection, the daylight and the start projection (the stages' stream:
/// its records, order and senses).
fn face_solid(n: &Graded, g: &GradeToDistance) -> Vec<u8> {
    let [a, b, c, d] = n.corners;
    let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let cross = |p: [f64; 3], q: [f64; 3]| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
    let unit = |v: [f64; 3]| {
        let k = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / k, v[1] / k, v[2] / k]
    };
    let neg = |v: [f64; 3]| [-v[0], -v[1], -v[2]];
    let centre = [(a[0] + b[0] + c[0] + d[0]) / 4.0, (a[1] + b[1] + c[1] + d[1]) / 4.0, (a[2] + b[2] + c[2] + d[2]) / 4.0];
    // The normal from the unit footprint and end projection, made unit
    // again: the stages' bits on both sides and at 2:1 and 4:1.
    let normal = unit(cross(unit(sub(a, b)), unit(sub(b, c))));
    let side = if g.left { sub(c, b) } else { neg(sub(c, b)) };
    let u = unit(cross(side, normal));
    let mut m = AsmModel {
        header: AsmHeader {
            product_id: g.product.clone(),
            product_version: "ASM 231.0.0.65535 NT".into(),
            timestamp: c_locale_time(g.now + f64::from(g.utc_offset)),
            tolerances: [1.0, 1e-06, 1e-10],
            ..AsmHeader::default()
        },
        entities: Vec::new(),
    };
    // Record indexes, as the stages lay them out.
    m.push(AsmClass::AsmHeader { version: "231.0.0.65535".into() });
    m.push(AsmClass::Body { head: -1, first_lump: 2, tail: [-1, -1] });
    m.push(AsmClass::Lump { head: -1, next_lump: -1, shell: 3, body: 1 });
    m.push(AsmClass::Shell { head: [-1, -1, -1], first_face: 4, mid: -1, lump: 2 });
    m.push(AsmClass::Face { prev: -1, next: -1, first_loop: 5, shell: 3, mid: -1, surface: 6, sense: false, side: false, third_sense: None });
    m.push(AsmClass::Loop { head: [-1, -1], first_coedge: 7, face: 4 });
    m.push(AsmClass::PlaneSurface { head: -1, origin: centre, normal, u_direction: u, unknown: [false; 5] });
    let coedge = |next, prev, edge, sense| AsmClass::Coedge { tolerant: false, head: -1, next, prev, partner: -1, edge, sense, loop_: 5, subtype_id: 0, pcurve: -1, extension: Vec::new() };
    let edge = |s, e, co, curve| AsmClass::Edge { tolerant: false, head: -1, start_vertex: s, start_param: 0.0, end_vertex: e, end_param: 1.0, coedge: co, curve, sense: false, marker: "unknown".into(), extension: Vec::new() };
    let line = |origin: [f64; 3], direction: [f64; 3]| AsmClass::StraightCurve { head: -1, origin, direction, parameter_range: Some((0.0, 1.0)) };
    let vertex = |edge, subtype_id, point| AsmClass::Vertex { tolerant: false, head: -1, edge, subtype_id, point, extension: Vec::new() };
    m.push(coedge(8, 9, 10, false)); // 7 footprint
    m.push(coedge(11, 7, 12, false)); // 8 end projection
    m.push(coedge(7, 11, 13, true)); // 9 start projection
    m.push(edge(14, 15, 7, 16)); // 10
    m.push(coedge(9, 8, 17, true)); // 11 daylight
    m.push(edge(15, 18, 8, 19)); // 12
    m.push(edge(14, 20, 9, 21)); // 13
    m.push(vertex(10, 0, 22)); // 14
    m.push(vertex(10, 1, 23)); // 15
    m.push(line(a, sub(b, a))); // 16
    m.push(edge(20, 18, 11, 24)); // 17
    m.push(vertex(17, 1, 25)); // 18
    m.push(line(b, sub(c, b))); // 19
    m.push(vertex(17, 0, 26)); // 20
    m.push(line(a, sub(d, a))); // 21
    m.push(AsmClass::Point { head: -1, position: a }); // 22
    m.push(AsmClass::Point { head: -1, position: b }); // 23
    m.push(line(d, sub(c, d))); // 24
    m.push(AsmClass::Point { head: -1, position: c }); // 25
    m.push(AsmClass::Point { head: -1, position: d }); // 26
    AsmSabWriter::write(&m)
}

/// `now` (seconds since 1970, local) as the solid stream's c-locale stamp
/// (`"Tue Dec 22 19:11:55 2026"`, a single-digit day space-padded).
fn c_locale_time(now: f64) -> String {
    let secs = now.max(0.0) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (proleptic Gregorian).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let weekday = (days + 4).rem_euclid(7) as usize;
    const W: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {} {:2} {:02}:{:02}:{:02} {}", W[weekday], M[(month - 1) as usize], day, rem / 3600, rem / 60 % 60, rem % 60, year)
}

fn bl(o: &mut Vec<bool>, v: i32) {
    match v {
        0 => o.extend([true, false]),
        1..=255 => {
            o.extend([false, true]);
            byte(o, v as u8);
        }
        _ => {
            o.extend([false, false]);
            for b in v.to_le_bytes() {
                byte(o, b);
            }
        }
    }
}

fn bs(o: &mut Vec<bool>, v: i16) {
    match v {
        0 => o.extend([true, false]),
        1..=255 => {
            o.extend([false, true]);
            byte(o, v as u8);
        }
        256 => o.extend([true, true]),
        _ => {
            o.extend([false, false]);
            for b in v.to_le_bytes() {
                byte(o, b);
            }
        }
    }
}

fn bd(o: &mut Vec<bool>, v: f64) {
    if v.to_bits() == 0 {
        o.extend([true, false]);
    } else if v == 1.0 {
        o.extend([false, true]);
    } else {
        o.extend([false, false]);
        for b in v.to_le_bytes() {
            byte(o, b);
        }
    }
}

fn byte(o: &mut Vec<bool>, b: u8) {
    for i in (0..8).rev() {
        o.push(b >> i & 1 == 1);
    }
}
