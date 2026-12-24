//! A new grading on a graded site: Grade to Distance from a lone feature
//! line, on one side, the application's Create Grading for one segment.
//!
//! Capture provenance: one drawing graded once per stage with the
//! application's Grading Creation Tools (2026-12-22): the same two-point
//! feature line graded with Grade to Distance left (10 at 2:1 twice, 15
//! at 2:1, 10 at 3:1, under another style, in another group) and right
//! (10 at 2:1, 8 at 4:1), and a second, shorter feature line at another
//! elevation graded left (8 at 4:1 up, 10 at 2:1 down); and three-point
//! feature lines graded 10 at 2:1 up, on the inside of their corner
//! (left of a left turn: 90°, 45° and 150° between the segments' lines)
//! and on the outside (right of a left turn, the same angles), 2026-12-23;
//! then three-point feature lines on the other side of a turn and with
//! the daylight below, and four-point ones with two corners (both outside,
//! outside then inside, inside then outside), 2026-12-24.
//! Each stage changes the site's container, the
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
//!   their index the end's point, the side in their flag word), a group
//!   element and its face element (the face's solid a four-sided plane a
//!   segment: footprint, end projection, daylight, start projection; a
//!   corner trims the inside's two at the offsets' meeting point and sets
//!   a cone between the outside's, the element's own graph its corners'
//!   lines one after another), the daylight's nodes (its ends; each
//!   corner's meeting point or arc's ends), three edges (daylight, its arc a bulge, start and end
//!   projection) and a graph face; the footprint's edge names the keys and
//!   the group, its points but the last the 0x30 marks and the new face's
//!   side; the island enters last (at the daylight's end on the right, the
//!   footprint's start on the left), the new face by its end projection.
//! - The container's references, in its lists' order: a key takes the
//!   copy (after a null), a group its styles, group and grading, a face
//!   four of the container (and two nulls an edge and a face of its own
//!   graph), an edge its feature line, a graph face its grading.
//! - The three feature lines (no style), the grading (its anchor as the
//!   caller gives it; its section counter the graph face; its run the
//!   footprint's edge and the group element) and the group's new member.
//!
//! Refused, by name: anything the stages do not show — a footprint that
//! is not a lone feature line of straight segments with free ends and one
//! elevation, a segment between two inside corners, a criteria not of the
//! distance form, a level slope, a container whose element references
//! cannot be placed by their neighbours, or that holds list forms whose
//! references are not known.

use super::super::alignment::KeyValue;
use super::super::bits::Bits;
use super::super::topology::{element, face_graph_size};
use super::grading_edit::{qualified_criteria, CriteriaBody};
use super::grading_entity::{face_skeleton, write_grading, GradingSkeleton};
use super::site::write_feature_line;
use super::support::*;
use crate::entities::acis::asm_sab::{AsmClass, AsmEntity, AsmHeader, AsmModel, AsmSabWriter};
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
    /// The footprint: a lone feature line of straight segments of a site.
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
    /// The daylight's points, from across the footprint's start to across
    /// its end: the footprint graded to `distance` at `slope` on the side.
    /// Between them, for each corner in order, the offsets' meeting point
    /// on its inside, or the ends of the arc about it on its outside. The
    /// caller solves them; the record stores them as given.
    pub daylight: Vec<[f64; 3]>,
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
    /// Where the grading's center marker and label stand. The caller
    /// places it; the record stores it as given. A grading read back keeps
    /// the one its record holds.
    pub anchor: [f64; 3],
}

/// The side's bit in a group, face and elevation-key word (`0x301` left,
/// `0x300` right; the keys' flag word carries it as bit 9).
const LEFT_WORD: i32 = 0x301;
const RIGHT_WORD: i32 = 0x300;
/// Edge flags of a feature line; the read mark (see the site writer).
const FEATURE_LINE_EDGE: i32 = 0x1_0030;
const READ_EDGE: i32 = 0x800;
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
            ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_FEATURE_LINE" => (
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
    let (container, site) = doc.objects.iter().filter(|(_, o)| matches!(o, ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE")).find_map(|(h, _)| {
        super::site::site_gradings(doc, *h).into_iter().find(|x| x.grading == grading).map(|x| (*h, x))
    })?;
    let layer = match doc.get_entity(grading)? {
        EntityType::Extended(x) => x.common.layer.clone(),
        _ => return None,
    };
    let feature_line = doc.entities().find_map(|e| match e {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_FEATURE_LINE" && a.feature_line_container() == Some(container.value()) && a.feature_line_edge() == Some(site.footprint_edge) => Some(x.common.handle),
            _ => None,
        },
        _ => None,
    })?;
    let group = doc.objects.iter().find_map(|(h, o)| match o {
        ObjectType::Civil(a) if a.dxf_name == "AECC_GRADING_GROUP" && a.typed_handles().iter().any(|r| r.0 == grading.value()) => Some(*h),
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
    // The edges' nodes, as the writer takes them: an arc's ends, not its
    // tessellation.
    let points = |id: i32| {
        let i = topology.edge_ids.iter().position(|e| *e == id)?;
        Some(topology.edges.get(i)?.iter().map(|v| crate::types::Vector3::new(v.point.x, v.point.y, v.z)).collect::<Vec<_>>())
    };
    let (foot, day) = (points(site.footprint_edge)?, points(site.daylight_edge)?);
    let (a, b, d0) = (foot.first()?, foot.get(1)?, day.first()?);
    let left = (b.x - a.x) * (d0.y - a.y) - (b.y - a.y) * (d0.x - a.x) > 0.0;
    Some(GradeToDistance {
        feature_line,
        group,
        criteria: copy.owner,
        style: site.cut_style,
        left,
        distance: value(0x3004)?,
        slope: value(0x3122)?,
        daylight: day.iter().map(|p| [p.x, p.y, p.z]).collect(),
        layer,
        user: String::new(),
        now: 0.0,
        utc_offset: 0,
        product: String::new(),
        anchor: super::grading_entity::grading_anchor(doc, grading)?,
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
            ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_FEATURE_LINE" => (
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
    let day_nodes: Vec<i32> = daylight.vertices.iter().map(|v| v.node).collect();
    if day_nodes.len() < 2 || day_nodes.windows(2).any(|w| w[1] != w[0] + 1) {
        return Err(invalid("the daylight edge is not the consecutive nodes this writer gives"));
    }
    let (start_node, end_node) = (day_nodes[0], day_nodes[day_nodes.len() - 1]);
    let ids = (k1 == k0 + 1 && site.start_edge == site.daylight_edge + 1 && site.end_edge == site.daylight_edge + 2)
        && (before.next_key, before.next_element, before.next_node, before.next_edge, before.next_face) == (k0 + 2, ge + 2, end_node + 1, site.daylight_edge + 3, face + 1);
    if !ids {
        return Err(invalid("the grading's ids are not the last the container gave (something was added after it)"));
    }
    // The container before the grading.
    let mut back = before.clone();
    let fe = ge + 1;
    let removed = [site.daylight_edge, site.start_edge, site.end_edge];
    back.keys.retain(|k| k.key != k0 && k.key != k1);
    back.elements.retain(|e| e.id != ge && e.id != fe);
    back.nodes.retain(|n| !day_nodes.contains(&n.id));
    back.edges.retain(|e| !removed.contains(&e.id));
    back.faces.retain(|x| x.id != face);
    // Fewer nodes, fewer buckets: the list ordered as at its size again
    // (the inverse of the order grading puts it in when it adds one).
    let bucket = hash_bucket(back.nodes.len());
    back.nodes.sort_by_key(|n| bucket(n.id));
    let bucket = hash_bucket(back.keys.len());
    back.keys.sort_by_key(|k| bucket(k.key));
    let bucket = hash_bucket(back.edges.len());
    back.edges.sort_by_key(|e| bucket(e.id));
    let bucket = hash_bucket(back.faces.len());
    back.faces.sort_by_key(|x| bucket(x.id));
    let node_ids: Vec<i32> = back.nodes.iter().map(|n| n.id).collect();
    for (i, n) in back.nodes.iter_mut().enumerate() {
        n.next = node_ids.get(i + 1).copied().unwrap_or(0);
    }
    let a = first.node;
    for e in &mut back.edges {
        if e.id == edge {
            let last = e.vertices.len() - 1;
            for v in &mut e.vertices[..last] {
                v.left = outside;
                v.right = outside;
                v.flags &= !0x30;
            }
            e.lists = Default::default();
        }
    }
    if let Some(island) = back.faces.iter_mut().find(|x| x.id == outside) {
        let left_by = if g.left { a } else { end_node };
        if let Some(l) = island.loops.iter_mut().find(|l| l.0 == left_by) {
            *l = (a, 0);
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
    let before_kept = Orders::of(&before).without(&[k0, k1], &removed, &[face]);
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
    let mut doubles = Vec::new();
    let suffix = planned.tail_with(&mut doubles);
    // The doubles the corner gives (the daylight's corner points, the
    // arc's bulge) as near as the application's own arithmetic: within
    // 1e-9; every other bit as written.
    let face_same = [&was, &now].iter().all(|v| v.len() > prefix.len() + suffix.len() && v.starts_with(&prefix) && ends_near(v, &suffix, &doubles));
    // The lists bucket by bucket, in any order within one: a bucket a later
    // grading split and taking it back merged keeps its ids, not their
    // order before the split (the references compare in the same order).
    let lists_same = by_bucket(&again.keys, |k| k.key) == by_bucket(&before.keys, |k| k.key)
        && again.nodes.len() == before.nodes.len()
        && by_bucket(&again.nodes, |n| n.id).iter().zip(&by_bucket(&before.nodes, |n| n.id)).all(|(p, q)| p.id == q.id && near(p.x, q.x) && near(p.y, q.y) && near(p.z, q.z))
        // An edge written this session (its last point's 0x8 mark, no read
        // mark) takes the read marks once a later grading is written: a
        // grading taken back after a later one finds its own edges so.
        && again.edges.len() == before.edges.len()
        && by_bucket(&again.edges, |e| e.id).into_iter().map(read_marked).zip(by_bucket(&before.edges, |e| e.id).into_iter().map(read_marked)).all(|(p, q)| edge_near(&p, &q))
        // The island's entries in any order: a grading on the left moves its
        // footprint's start entry to the end, and taking it back leaves it
        // there.
        && by_bucket(&again.faces, |x| x.id).into_iter().map(|x| island_sorted(x, outside)).eq(by_bucket(&before.faces, |x| x.id).into_iter().map(|x| island_sorted(x, outside)))
        && again.elements.len() == before.elements.len()
        && again.elements.iter().zip(&before.elements).all(|(p, q)| p.id == q.id && (p.id == fe || p == q));
    if !(lists_same && face_same) {
        return Err(invalid("the container is not the form this writer grades (graded again, its lists differ)"));
    }
    // The face's four references and its graph's nulls: where grading
    // again puts them.
    let block = 4 + planned.inner.refs();
    let mut found = None;
    for i in key_at..elements_end.saturating_sub(block - 1) {
        if drop.contains(&i) || !(i..i + 4).all(|k| refs[k].1 == container.value() && !drop.contains(&k)) || !(i + 4..i + block).all(|k| refs[k].1 == 0 && !drop.contains(&k)) {
            continue;
        }
        let without = kept(&(i..i + block).collect::<Vec<_>>());
        let Some(without) = move_refs(&without, &before_kept, &Orders::of(&back)) else { continue };
        let placed = again.place_refs(doc, without.clone(), &planned, container, copy, g, [lines[0], lines[1], lines[2]], grading)?;
        let Some(placed) = move_refs(&placed, &Orders::of(&again), &Orders::of(&before)) else { continue };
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
            if let ExtendedEntityData::Civil(a) = &x.data {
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
fn write_copy(doc: &mut CadDocument, source: &crate::classes::ToolsetObject, body: &CriteriaBody, copy: Handle, g: &GradeToDistance) -> Result<(), DxfError> {
    // The copy's id: a derived id no criteria uses yet.
    let mut top = 0_i32;
    let mut names = 0_u64;
    #[expect(clippy::iter_over_hash_type, reason = "the highest id and a count, whatever the order")]
    for o in doc.objects.values() {
        if let ObjectType::Civil(a) = o {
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

/// Two doubles within 1e-9 (relative above 1).
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Two edges alike but for their bulges' last digits (see [`near`]).
fn edge_near(p: &Edge, q: &Edge) -> bool {
    (p.id, p.flags, &p.lists) == (q.id, q.flags, &q.lists)
        && p.vertices.len() == q.vertices.len()
        && p.vertices.iter().zip(&q.vertices).all(|(a, b)| {
            (a.kind, a.flags, a.node, a.left, a.right) == (b.kind, b.flags, b.node, b.left, b.right)
                && match (a.bulge, b.bulge) {
                    (Some(x), Some(y)) => near(x, y),
                    (x, y) => x == y,
                }
        })
}

/// Whether `v` ends with `suffix`, the doubles starting at `doubles` (in
/// `suffix`) [`near`] and every other bit the same.
fn ends_near(v: &[bool], suffix: &[bool], doubles: &[usize]) -> bool {
    let Some(off) = v.len().checked_sub(suffix.len()) else { return false };
    let value = |b: &[bool]| f64::from_le_bytes(std::array::from_fn(|k| b[8 * k..8 * k + 8].iter().fold(0u8, |a, x| a << 1 | u8::from(*x))));
    let mut i = 0;
    while i < suffix.len() {
        let full = doubles.contains(&i) && suffix[i..i + 2] == [false, false] && v[off + i..off + i + 2] == [false, false];
        if full {
            if !near(value(&suffix[i + 2..i + 66]), value(&v[off + i + 2..off + i + 66])) {
                return false;
            }
            i += 66;
        } else {
            if v[off + i] != suffix[i] {
                return false;
            }
            i += 1;
        }
    }
    true
}

/// `e` with the read marks a written edge takes (see `Container::grade`).
fn read_marked(e: &Edge) -> Edge {
    let mut e = e.clone();
    e.flags |= READ_EDGE;
    if let Some(last) = e.vertices.last_mut() {
        last.flags &= !8;
    }
    // A grading's end projection (0x22) takes 0x10 too once a later
    // grading is written, as its start projection has (0x32); a feature
    // line touched in the session its points' 0x30 (another grading in it
    // marks a line it did not grade).
    let last = e.vertices.len().saturating_sub(1);
    for v in &mut e.vertices[..last] {
        v.flags |= 0x30;
    }
    e
}

/// Nodes in bucket order, each bucket's by id (see [`hash_bucket`]).
fn by_bucket<T>(list: &[T], id: impl Fn(&T) -> i32) -> Vec<&T> {
    let bucket = hash_bucket(list.len());
    let mut v: Vec<&T> = list.iter().collect();
    v.sort_by_key(|x| (bucket(id(x)), id(x)));
    v
}

/// Face `x` with its loop entries sorted when it is `island`.
fn island_sorted(x: &Face, island: i32) -> Face {
    let mut x = x.clone();
    if x.id == island {
        x.loops.sort_unstable();
    }
    x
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
    let Some(ObjectType::Civil(a)) = doc.objects.get(&group) else {
        return Err(invalid("the group's record was not found"));
    };
    let mut raw = a.raw_dwg_data.clone().ok_or_else(|| invalid("the group's record carries no raw bytes"))?;
    let members: Vec<u64> = a.typed_handles().into_iter().map(|r| r.0).filter(|v| matches!(doc.get_entity(Handle::new(*v)), Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Civil(d) if d.dxf_name == "AECC_GRADING"))).collect();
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
        let Some(ObjectType::Civil(a)) = doc.objects.get_mut(&group) else {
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
    let Some(ObjectType::Civil(a)) = doc.objects.get_mut(&group) else {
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
    /// Per footprint segment, its face before the corners trim it:
    /// segment start and end, the end's and the start's offset.
    quads: Vec<[[f64; 3]; 4]>,
    /// The footprint's corners in order, the one between each segment and
    /// the next.
    corners: Vec<Corner>,
    inner: Inner,
    length: f64,
    anchor: [f64; 3],
    /// The keys (with their reference counts), edges and graph faces in
    /// the container's order before: a list that adds a bucket is ordered
    /// anew, and its references move with it (see [`move_refs`]).
    before: Orders,
}

/// A container's keys (each with its reference count), edges and graph
/// faces in list order.
#[derive(Debug, Clone, Default)]
struct Orders {
    keys: Vec<(i32, usize)>,
    edges: Vec<(i32, usize)>,
    faces: Vec<(i32, usize)>,
}

impl Orders {
    fn of(c: &Container) -> Self {
        Orders {
            keys: c.keys.iter().map(|k| (k.key, if k.form == 22 { 2 } else { 1 })).collect(),
            edges: c.edges.iter().map(|e| (e.id, 2)).collect(),
            faces: c.faces.iter().map(|x| (x.id, 2)).collect(),
        }
    }

    /// Without the keys, edges and faces named.
    fn without(&self, keys: &[i32], edges: &[i32], faces: &[i32]) -> Self {
        let keep = |l: &[(i32, usize)], gone: &[i32]| l.iter().filter(|x| !gone.contains(&x.0)).copied().collect();
        Orders { keys: keep(&self.keys, keys), edges: keep(&self.edges, edges), faces: keep(&self.faces, faces) }
    }
}

/// The references of a container whose keys, edges and graph faces are
/// listed in the order `from` gives, moved to the order `to` gives (the
/// same entries): the keys' from the start, the edges' and faces' at the
/// end, the elements' between them as they are.
fn move_refs(refs: &[Ref], from: &Orders, to: &Orders) -> Option<Vec<Ref>> {
    let count = |l: &[(i32, usize)]| l.iter().map(|x| x.1).sum::<usize>();
    let tail = count(&from.edges) + count(&from.faces);
    let elements_end = refs.len().checked_sub(tail)?;
    let moved = |part: &[Ref], from: &[(i32, usize)], to: &[(i32, usize)]| -> Option<Vec<Ref>> {
        let mut at = 0;
        let mut slices = Vec::new();
        for (id, n) in from {
            slices.push((*id, part.get(at..at + n)?));
            at += n;
        }
        (at == part.len() && to.len() == from.len()).then_some(())?;
        to.iter().map(|(id, _)| slices.iter().find(|x| x.0 == *id).map(|x| x.1.to_vec())).collect::<Option<Vec<_>>>().map(|v| v.concat())
    };
    let keys_end = count(&from.keys);
    let edges_end = elements_end + count(&from.edges);
    let mut out = moved(refs.get(..keys_end)?, &from.keys, &to.keys)?;
    out.extend_from_slice(refs.get(keys_end..elements_end)?);
    out.extend(moved(&refs[elements_end..edges_end], &from.edges, &to.edges)?);
    out.extend(moved(&refs[edges_end..], &from.faces, &to.faces)?);
    Some(out)
}

/// A footprint's corner, as its daylight turns it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Corner {
    /// The inside of the turn: the offsets meet at one point.
    Miter([f64; 3]),
    /// The outside: an arc about the corner `at` from `q1` to `q2`, its
    /// sweep (radians, counter-clockwise).
    Arc { at: [f64; 3], q1: [f64; 3], q2: [f64; 3], sweep: f64 },
}

/// The face element's own graph: its corners' edges (the face's nodes from
/// 1, edges `(first point's flags, from, to, last point's flags)`, the
/// face's entries, one a corner).
#[derive(Debug, Clone, Default, PartialEq)]
struct Inner {
    nodes: Vec<[f64; 3]>,
    edges: Vec<(i32, i32, i32, i32)>,
    entries: Vec<(i32, i32)>,
}

impl Inner {
    /// The references the graph takes: two nulls an edge and a face.
    fn refs(&self) -> usize {
        2 * (self.edges.len() + usize::from(!self.entries.is_empty()))
    }

    /// A corner's graph after the ones before: its nodes and edges
    /// numbered on, its first edge marked as a later corner's (0x80), and
    /// every edge but the graph's last marked 0x30.
    fn push(&mut self, corner: Inner) {
        let k = self.nodes.len() as i32;
        let later = !self.edges.is_empty();
        self.nodes.extend(corner.nodes);
        for (i, (flags, from, to, end)) in corner.edges.into_iter().enumerate() {
            if let Some(last) = self.edges.last_mut() {
                last.0 |= 0x30;
            }
            self.edges.push((if later && i == 0 { flags | 0x80 } else { flags }, from + k, to + k, end));
        }
        self.entries.extend(corner.entries.into_iter().map(|(node, rank)| (node + k, rank)));
    }

    /// The graph after the face's solid: the gate, nodes, edges, faces
    /// and the zero before the parent (empty: the stages' straight run).
    /// The solid stream's writer ends on the face's own element list and
    /// the gate's two code bits: the gate's four bytes start here. Notes
    /// in `doubles` where each node's doubles start.
    fn bits_with(&self, doubles: &mut Vec<usize>) -> Vec<bool> {
        let mut o = Vec::new();
        bl(&mut o, GATE);
        o.drain(..2);
        let n = self.nodes.len() as i32;
        bl(&mut o, n + 1);
        bl(&mut o, n);
        bl(&mut o, i32::from(n > 0));
        for (i, p) in self.nodes.iter().enumerate() {
            for v in p {
                doubles.push(o.len());
                bd(&mut o, *v);
            }
            o.extend([false, true, false]);
            bl(&mut o, if (i as i32) + 1 < n { i as i32 + 2 } else { 0 });
        }
        bl(&mut o, self.edges.len() as i32 + 1);
        bl(&mut o, self.edges.len() as i32);
        for (i, (flags, from, to, end)) in self.edges.iter().enumerate() {
            for x in [0, i as i32 + 1, 0x30, 2, 0, 0, *flags, *from, 1, 1, 2, *end, *to, 0, 0, 0, 0, 0, 0] {
                bl(&mut o, x);
            }
        }
        bl(&mut o, 2);
        bl(&mut o, i32::from(!self.entries.is_empty()));
        if !self.entries.is_empty() {
            for x in [1, 1, 7, self.entries.len() as i32] {
                bl(&mut o, x);
            }
            for (node, k) in &self.entries {
                bl(&mut o, *node);
                bl(&mut o, *k);
            }
        }
        bl(&mut o, 0);
        o
    }
}

impl Graded {
    /// The face element after its solid: its graph, parent, and the
    /// footprint's length.
    fn tail(&self) -> Vec<bool> {
        self.tail_with(&mut Vec::new())
    }

    /// [`Graded::tail`], noting where its graph's doubles start.
    fn tail_with(&self, doubles: &mut Vec<usize>) -> Vec<bool> {
        let mut o = self.inner.bits_with(doubles);
        bl(&mut o, self.group_element);
        bl(&mut o, 0);
        bl(&mut o, 0);
        bd(&mut o, 0.0);
        bd(&mut o, self.length);
        o
    }
}

/// The references a face element's own graph takes: two nulls an edge and
/// a face (see [`Inner::refs`]). `None` when the element does not read.
fn graph_refs(bits: &[bool]) -> Option<usize> {
    let data: Vec<u8> = bits.chunks(8).map(|c| c.iter().enumerate().fold(0, |v, (i, b)| v | u8::from(*b) << (7 - i))).collect();
    let (edges, faces) = face_graph_size(&data, 0, bits.len())?;
    Some(2 * (edges + faces))
}

/// Which of a node's two edges a face enters by: its rank by direction
/// (counter-clockwise from east) among the node's edges.
fn entry_rank(at: [f64; 3], by: [f64; 3], other: [f64; 3]) -> i32 {
    let angle = |p: [f64; 3]| (p[1] - at[1]).atan2(p[0] - at[0]).rem_euclid(std::f64::consts::TAU);
    i32::from(angle(by) > angle(other))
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
        let v = &fp.vertices;
        let count = v.len();
        let lone = count >= 2
            && v[0].kind == 0
            && v[count - 1].kind == 2
            && v[1..count - 1].iter().all(|x| x.kind == 0 && x.flags & !0x30 == 0x2)
            && v[..count - 1].iter().all(|x| x.left == outside && x.right == outside)
            && fp.flags & !READ_EDGE == FEATURE_LINE_EDGE
            // The 0x30 marks: set on a feature line drawn or touched in the
            // session that saved it too, not only on a graded one.
            && v[0].flags & !0x30 == 0x82
            && fp.lists.iter().all(|l| l.is_empty());
        if !lone {
            return Err(invalid("the footprint is not a lone feature line of straight segments (the stages' forms)"));
        }
        let ids: Vec<i32> = v.iter().map(|x| x.node).collect();
        let shared = self.edges.iter().filter(|e| e.id != edge).any(|e| e.vertices.iter().any(|x| ids.contains(&x.node)));
        if shared {
            return Err(invalid("the footprint's points meet other edges (the stages grade a free feature line)"));
        }
        let mut points = Vec::new();
        for id in &ids {
            let n = self.nodes.iter().find(|n| n.id == *id).ok_or_else(|| invalid("a footprint node is missing"))?;
            points.push([n.x, n.y, n.z]);
        }
        let foot = points[0][2];
        if points.iter().any(|p| p[2] != foot) {
            return Err(invalid("the footprint is not level (the stages grade a level feature line)"));
        }
        let span = |p: [f64; 3], q: [f64; 3]| (q[0] - p[0]).hypot(q[1] - p[1]);
        if points.windows(2).any(|w| span(w[0], w[1]) <= 0.0) {
            return Err(invalid("a footprint segment has no length"));
        }
        let length: f64 = points.windows(2).map(|w| span(w[0], w[1])).sum();
        // The daylight, as the caller solved it: `d` across from the
        // footprint's start, `c` across from its end.
        let given = &g.daylight;
        let (Some(&d), Some(&c)) = (given.first(), given.last()) else {
            return Err(invalid("the daylight has no points"));
        };
        if !given.iter().flatten().all(|v| v.is_finite()) || given.windows(2).any(|w| w[0][0] == w[1][0] && w[0][1] == w[1][1]) {
            return Err(invalid("the daylight's points must be distinct finite points"));
        }
        if count == 2 && given.len() != 2 {
            return Err(invalid("the daylight of a footprint of two points has two points"));
        }
        let z = d[2];
        if count > 2 && given.iter().any(|q| q[2] != z) {
            return Err(invalid("the daylight's points are not at one elevation"));
        }
        let unit = |p: [f64; 3], q: [f64; 3]| {
            let k = span(p, q);
            [(q[0] - p[0]) / k, (q[1] - p[1]) / k]
        };
        let along = |from: [f64; 3], to: [f64; 3], u: [f64; 2]| (to[0] - from[0]) * u[0] + (to[1] - from[1]) * u[1];
        let run = |from: [f64; 3], u: [f64; 2], by: f64| [from[0] + by * u[0], from[1] + by * u[1], z];
        // Each corner takes the daylight's points across from it: the
        // offsets' meeting point on its inside, the arc's two ends on its
        // outside.
        let mut day = vec![d];
        let mut corners = Vec::new();
        let mut inner = Inner::default();
        let mut next = 1;
        let mismatch = || invalid("the daylight's points do not match the footprint's corners (one on the inside of each, the arc's two ends on the outside)");
        for i in 1..count - 1 {
            let (p, u1, u2) = (points[i], unit(points[i - 1], points[i]), unit(points[i], points[i + 1]));
            let turn = u1[0] * u2[1] - u1[1] * u2[0];
            if turn.abs() < 1e-9 {
                return Err(invalid("the footprint does not turn at a middle point"));
            }
            if (turn > 0.0) != g.left {
                let (Some(&q1), Some(&q2)) = (given.get(next), given.get(next + 1)) else {
                    return Err(mismatch());
                };
                next += 2;
                // The arc's sweep about the corner, as the record's bulge
                // stores it.
                let (r1, r2) = ([q1[0] - p[0], q1[1] - p[1]], [q2[0] - p[0], q2[1] - p[1]]);
                let sweep = (r1[0] * r2[1] - r1[1] * r2[0]).atan2(r1[0] * r2[0] + r1[1] * r2[1]);
                // On the left of a right turn the arc's edge runs back to
                // the corner, its end marked.
                inner.push(if g.left {
                    Inner { nodes: vec![q1, p, q2], edges: vec![(0x32, 1, 2, 0xA), (0x82, 3, 2, 0x80_000A)], entries: vec![(1, 0)] }
                } else {
                    Inner { nodes: vec![p, q1, q2], edges: vec![(0x32, 1, 2, 0xA), (0x80_0002, 1, 3, 0xA)], entries: vec![(1, entry_rank(p, q1, q2))] }
                });
                day.extend([q1, q2]);
                corners.push(Corner::Arc { at: p, q1, q2, sweep });
            } else {
                let Some(&m) = given.get(next) else {
                    return Err(mismatch());
                };
                next += 1;
                let after = given.get(next).copied().unwrap_or(c);
                if along(*day.last().unwrap(), m, u1) <= 0.0 || along(m, after, u2) <= 0.0 {
                    return Err(invalid("the daylight's offsets cross before a corner (the footprint's segments are too short for the distance)"));
                }
                // From the meeting point on the left, from the corner on
                // the right.
                inner.push(Inner { nodes: if g.left { vec![m, p] } else { vec![p, m] }, edges: vec![(0x2, 1, 2, 0xA)], entries: vec![(1, 0)] });
                day.push(m);
                corners.push(Corner::Miter(m));
            }
        }
        if next != given.len() - 1 {
            return Err(mismatch());
        }
        day.push(c);
        // Each segment's face before the corners trim it ends where its
        // daylight, run on along the segment, is across from the corner.
        let mut quads = Vec::new();
        for j in 0..count - 1 {
            let (p, q, u) = (points[j], points[j + 1], unit(points[j], points[j + 1]));
            let from = if j == 0 { Some(d) } else if let Corner::Arc { q2, .. } = corners[j - 1] { Some(q2) } else { None };
            let to = if j == count - 2 { Some(c) } else if let Corner::Arc { q1, .. } = corners[j] { Some(q1) } else { None };
            let (from, to) = match (from, to) {
                (Some(f), Some(t)) => (f, t),
                (Some(f), None) => (f, run(f, u, span(p, q))),
                (None, Some(t)) => (run(t, u, -span(p, q)), t),
                (None, None) => return Err(invalid("a segment between two inside corners is not a form the stages measured")),
            };
            quads.push([p, q, to, from]);
        }
        let anchor = g.anchor;
        if !anchor.iter().all(|v| v.is_finite()) {
            return Err(invalid("the grading's anchor must be a finite point"));
        }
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
            quads,
            corners: corners.clone(),
            inner,
            length,
            anchor,
            before: Orders::of(self),
        };
        let first_node = self.next_node;
        let day_ids: Vec<i32> = (0..day.len() as i32).map(|i| first_node + i).collect();
        let (start_node, end_node) = (first_node, *day_ids.last().unwrap());
        // The keys: the footprint's start and end.
        let mut new_keys = Vec::new();
        for (key, index) in graded.keys.iter().zip([0.0, (count - 1) as f64]) {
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
        insert_hashed(&mut self.keys, new_keys, |k| k.key, true)?;
        // The elements (bits written later; placeholders keep the order).
        let new_elements = vec![
            Element { id: graded.group_element, kind: 2, bits: Vec::new() },
            Element { id: graded.face_element, kind: 1, bits: Vec::new() },
        ];
        self.next_element += 2;
        insert_hashed(&mut self.elements, new_elements, |e| e.id, false)?;
        // The nodes: the daylight's points.
        let new_nodes = day.iter().zip(&day_ids).map(|(p, id)| Node { id: *id, x: p[0], y: p[1], z: p[2], next: 0 }).collect();
        self.next_node += day.len() as i32;
        insert_hashed(&mut self.nodes, new_nodes, |n| n.id, true)?;
        let node_ids: Vec<i32> = self.nodes.iter().map(|n| n.id).collect();
        for (i, n) in self.nodes.iter_mut().enumerate() {
            n.next = node_ids.get(i + 1).copied().unwrap_or(0);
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
                // A grading's end projection written this session takes
                // 0x10 too, as its start projection has (0x32).
                if let Some(first) = e.vertices.first_mut().filter(|v| v.flags == 0x22) {
                    first.flags |= 0x10;
                }
            }
            if e.id == edge {
                let (l, r) = sides(g.left);
                let last = e.vertices.len() - 1;
                for x in &mut e.vertices[..last] {
                    x.left = l;
                    x.right = r;
                    x.flags |= 0x30;
                }
                e.lists[0] = graded.keys.to_vec();
                e.lists[1] = vec![graded.group_element];
            }
        }
        let new_edge = |id: i32, points: Vec<(i32, i32, i32, Option<f64>)>, face_left: bool| {
            let (l, r) = sides(face_left);
            let last = points.len() - 1;
            Edge {
                id,
                flags: FEATURE_LINE_EDGE,
                vertices: points.into_iter().enumerate().map(|(i, (kind, flags, node, bulge))| if i == last { Vertex { kind, flags, node, left: 0, right: 0, bulge } } else { Vertex { kind, flags, node, left: l, right: r, bulge } }).collect(),
                lists: [Vec::new(), Vec::new(), vec![graded.face_element], Vec::new()],
            }
        };
        let mut daylight = vec![(0, 0xB2, start_node, None)];
        let mut ids_on = day_ids[1..].iter().copied();
        for corner in &corners {
            let id = ids_on.next().unwrap_or(0);
            match corner {
                Corner::Miter(_) => daylight.push((0, 0x32, id, None)),
                Corner::Arc { sweep, .. } => {
                    daylight.push((1, 0x10F_0032, id, Some((sweep / 4.0).tan())));
                    daylight.push((0, 0x32, ids_on.next().unwrap_or(0), None));
                }
            }
        }
        daylight.push((2, 0xA, end_node, None));
        let (a_node, b_node) = (ids[0], ids[count - 1]);
        let new_edges = vec![
            new_edge(graded.daylight, daylight, !g.left),
            new_edge(graded.start_edge, vec![(0, 0x32, a_node, None), (2, 0xA, start_node, None)], !g.left),
            new_edge(graded.end_edge, vec![(0, 0x22, b_node, None), (2, 0xA, end_node, None)], g.left),
        ];
        self.next_edge += 3;
        insert_hashed(&mut self.edges, new_edges, |e| e.id, true)?;
        // The faces: the new one enters at the footprint's end (right) or
        // the daylight's (left) by the end projection; the island's entry
        // at the footprint's start leaves, and the island enters last at
        // the daylight's end (right) or the footprint's start (left).
        let (c_end, b_end) = (day[day.len() - 1], points[count - 1]);
        let entry = if g.left { (end_node, entry_rank(c_end, b_end, day[day.len() - 2])) } else { (b_node, entry_rank(b_end, c_end, points[count - 2])) };
        let island = self.faces.iter_mut().find(|x| x.id == outside).ok_or_else(|| invalid("the footprint's face is missing"))?;
        let at = island.loops.iter().position(|l| *l == (a_node, 0)).ok_or_else(|| invalid("the footprint's face does not enter at its start (the stages' island form)"))?;
        island.loops.remove(at);
        // The island leaves the footprint's start along the footprint
        // (left), the daylight's end along the end projection (right).
        island.loops.push(if g.left { (a_node, entry_rank(points[0], points[1], day[0])) } else { (end_node, entry_rank(c_end, b_end, day[day.len() - 2])) });
        let new_faces = vec![Face { id: graded.face, id2: graded.face, flags: 0xE, loops: vec![entry] }];
        self.next_face += 1;
        insert_hashed(&mut self.faces, new_faces, |x| x.id, true)?;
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
        face.extend(n.tail());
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
        // The old entries' references in the lists' new order.
        let now = Orders::of(self).without(&n.keys, &[n.daylight, n.start_edge, n.end_edge], &[n.face]);
        let refs = move_refs(&refs, &n.before, &now).ok_or_else(|| invalid("the container's references do not follow its lists"))?;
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
        let grading_entity = |h: u64| matches!(doc.get_entity(Handle::new(h)), Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING"));
        let blocks: Vec<usize> = (key_refs + 2..elements_end.saturating_sub(3))
            .filter(|&i| is(refs[i].1, "AECC_GRADING_STYLE") && (refs[i + 1].1 == 0 || is(refs[i + 1].1, "AECC_GRADING_STYLE")) && is(refs[i + 2].1, "AECC_GRADING_GROUP") && grading_entity(refs[i + 3].1))
            .map(|i| i - 2)
            .collect();
        let old_groups: Vec<i32> = self.elements.iter().filter(|e| e.kind == 2 && !is_new_element(e.id)).map(|e| e.id).collect();
        if blocks.len() != old_groups.len() {
            return Err(invalid("the container's group references do not match its groups"));
        }
        let block_of = |id: i32| old_groups.iter().position(|x| *x == id).map(|i| blocks[i]);
        // Where each old element's references start: a group's block of
        // six, a face's four container references and its graph's nulls;
        // `None` unless they add up to the list and meet the blocks.
        let old: Vec<&Element> = self.elements.iter().filter(|e| !is_new_element(e.id)).collect();
        let start_of = |id: i32| -> Option<usize> {
            let i = old.iter().position(|e| e.id == id)?;
            // Counted on from the nearest group before it (or the list's
            // start): faces between take four and their graph's.
            let from = old[..i].iter().rposition(|e| e.kind == 2 && block_of(e.id).is_some());
            let mut at = from.map_or(key_refs, |j| block_of(old[j].id).unwrap() + 6);
            for e in &old[from.map_or(0, |j| j + 1)..i] {
                (e.kind == 1).then_some(())?;
                at += 4 + graph_refs(&e.bits)?;
            }
            Some(at)
        };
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
                // Between faces: where the element after it starts, the
                // old elements' references counted from the list's start.
                Some(&q) => start_of(q).ok_or_else(|| invalid("a new element's references cannot be placed by its neighbours in the container's list")),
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
        let mut face_refs = vec![soft(container.value()); 4];
        face_refs.extend(vec![soft(0); n.inner.refs()]);
        inserts.push((face_at, 1000 + fi, face_refs));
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

/// The bucket of a key in a hashed list of `count` entries: eight
/// buckets, one more for each eight entries past 64, split linearly.
fn hash_bucket(count: usize) -> impl Fn(i32) -> i32 {
    let mut buckets = 8;
    while count > 8 * buckets {
        buckets += 1;
    }
    let level = 1 << buckets.ilog2();
    let split = (buckets - level) as i32;
    let level = level as i32;
    move |key: i32| {
        let b = key.rem_euclid(level);
        if b < split { key.rem_euclid(2 * level) } else { b }
    }
}

/// Inserts `new` (ids above every listed one) into a list in the
/// container's hash order (see the site writer's `hash_order`): each at
/// the end of its bucket. A count that adds a bucket moves the old ids of
/// the split bucket to the new one, their order kept (measured on the
/// nodes: 80 to 84 moved 26, 58, 74 and 90 after bucket 9); `reorder`
/// allows it, else (a list whose references follow its order) it is
/// refused.
fn insert_hashed<T>(list: &mut Vec<T>, new: Vec<T>, id: impl Fn(&T) -> i32, reorder: bool) -> Result<(), DxfError> {
    let bucket = hash_bucket(list.len() + new.len());
    if list.windows(2).any(|w| bucket(id(&w[0])) > bucket(id(&w[1]))) {
        if !reorder {
            return Err(invalid("the container's list would be ordered anew at its new size (not measured)"));
        }
        list.sort_by_key(|x| bucket(id(x)));
    }
    for x in new {
        let b = bucket(id(&x));
        let at = list.iter().position(|y| bucket(id(y)) > b).unwrap_or(list.len());
        list.insert(at, x);
    }
    Ok(())
}

/// The face's solid: a lump a footprint segment, the last segment's first
/// (the stages' streams: their records, order and senses). A segment's
/// face is a plane bounded by the footprint, the end projection, the
/// daylight and the start projection; an inside corner trims the two
/// faces at the line from the corner to the offsets' meeting point, an
/// outside corner sets a cone's lump between them. The records number in
/// the order the stream walks them: breadth first from the body, each
/// record's references in field order.
fn face_solid(n: &Graded, g: &GradeToDistance) -> Vec<u8> {
    let mut s = Solid(vec![AsmClass::AsmHeader { version: "231.0.0.65535".into() }, AsmClass::Body { head: -1, first_lump: 2, tail: [-1, -1] }]);
    // From the last segment back to the first, each outside corner's
    // cone after the segment it leads into; an inside corner trims the
    // segments either side of it to the offsets' meeting point.
    enum Part {
        Quad(usize, Option<(bool, P3)>),
        Cone(P3, P3, P3, f64),
    }
    let mut parts = Vec::new();
    for j in (0..n.quads.len()).rev() {
        let before = j.checked_sub(1).map(|i| n.corners[i]);
        let trim = match (n.corners.get(j), before) {
            (Some(Corner::Miter(m)), _) => Some((true, *m)),
            (_, Some(Corner::Miter(m))) => Some((false, m)),
            _ => None,
        };
        parts.push(Part::Quad(j, trim));
        if let Some(Corner::Arc { at, q1, q2, sweep }) = before {
            parts.push(Part::Cone(at, q1, q2, sweep));
        }
    }
    let lumps: Vec<i32> = parts.iter().map(|_| s.reserve()).collect();
    if let AsmClass::Body { first_lump, .. } = &mut s.0[1] {
        *first_lump = lumps[0];
    }
    for (i, part) in parts.into_iter().enumerate() {
        let next = lumps.get(i + 1).copied().unwrap_or(-1);
        match part {
            Part::Quad(j, trim) => s.quad(lumps[i], next, n.quads[j], trim),
            Part::Cone(at, q1, q2, sweep) => {
                // The cone's axis points to the daylight (down when it
                // falls); an arc turning clockwise about it (the left of a
                // right turn, or a falling daylight) stands from its end.
                let up = if q1[2] < at[2] { -1.0 } else { 1.0 };
                if sweep * up < 0.0 {
                    s.cone(lumps[i], next, at, q2, q1, -sweep * up, up);
                } else {
                    s.cone(lumps[i], next, at, q1, q2, sweep * up, up);
                }
            }
        }
    }
    let m = AsmModel {
        header: AsmHeader {
            product_id: g.product.clone(),
            product_version: "ASM 231.0.0.65535 NT".into(),
            timestamp: c_locale_time(g.now + f64::from(g.utc_offset)),
            tolerances: [1.0, 1e-06, 1e-10],
            ..AsmHeader::default()
        },
        entities: s.ordered().into_iter().map(|class| AsmEntity { attribute: -1, class }).collect(),
    };
    AsmSabWriter::write(&m)
}

type P3 = [f64; 3];

fn sub(p: P3, q: P3) -> P3 {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}

fn unit(v: P3) -> P3 {
    let k = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / k, v[1] / k, v[2] / k]
}

fn dist(p: P3, q: P3) -> f64 {
    let v = sub(q, p);
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// A solid's records by provisional index (0 the header, 1 the body),
/// numbered in stream order by [`Solid::ordered`].
struct Solid(Vec<AsmClass>);

impl Solid {
    fn reserve(&mut self) -> i32 {
        self.0.push(AsmClass::Point { head: -1, position: [0.0; 3] });
        self.0.len() as i32 - 1
    }

    fn set(&mut self, at: i32, class: AsmClass) {
        self.0[at as usize] = class;
    }

    fn add(&mut self, class: AsmClass) -> i32 {
        self.0.push(class);
        self.0.len() as i32 - 1
    }

    /// A lump with one face on `surface`; returns the face's loop and the
    /// face.
    fn lump(&mut self, lump: i32, next_lump: i32, surface: AsmClass, cone: bool) -> (i32, i32) {
        let (shell, face, lp) = (self.reserve(), self.reserve(), self.reserve());
        let surface = self.add(surface);
        self.set(lump, AsmClass::Lump { head: -1, next_lump, shell, body: 1 });
        self.set(shell, AsmClass::Shell { head: [-1, -1, -1], first_face: face, mid: -1, lump });
        self.set(face, AsmClass::Face { prev: -1, next: -1, first_loop: lp, shell, mid: -1, surface, sense: false, side: cone, third_sense: cone.then_some(false) });
        (lp, face)
    }

    /// The loop's coedges, in loop order, on `edges` with `senses`; the
    /// loop starts at the first.
    fn ring(&mut self, (lp, face): (i32, i32), edges: &[i32], senses: &[bool]) -> Vec<i32> {
        let co: Vec<i32> = edges.iter().map(|_| self.reserve()).collect();
        let k = co.len();
        for i in 0..k {
            let class = AsmClass::Coedge { tolerant: false, head: -1, next: co[(i + 1) % k], prev: co[(i + k - 1) % k], partner: -1, edge: edges[i], sense: senses[i], loop_: lp, subtype_id: 0, pcurve: -1, extension: Vec::new() };
            self.set(co[i], class);
        }
        self.set(lp, AsmClass::Loop { head: [-1, -1], first_coedge: co[0], face });
        co
    }

    #[expect(clippy::too_many_arguments, reason = "one argument per edge field")]
    fn edge(&mut self, at: i32, start: i32, start_param: f64, end: i32, end_param: f64, coedge: i32, curve: AsmClass) {
        let curve = self.add(curve);
        self.set(at, AsmClass::Edge { tolerant: false, head: -1, start_vertex: start, start_param, end_vertex: end, end_param, coedge, curve, sense: false, marker: "unknown".into(), extension: Vec::new() });
    }

    /// A vertex on `edge` (its end when `end`) at `p`.
    fn vertex(&mut self, at: i32, edge: i32, end: bool, p: P3) {
        let point = self.add(AsmClass::Point { head: -1, position: p });
        self.set(at, AsmClass::Vertex { tolerant: false, head: -1, edge, subtype_id: i32::from(end), point, extension: Vec::new() });
    }

    /// A segment's plane lump on `q` (start, end, end offset, start
    /// offset); with `trim`, the corner's line at its end (`true`) or
    /// start, to the offsets' meeting point.
    fn quad(&mut self, lump: i32, next_lump: i32, q: [P3; 4], trim: Option<(bool, P3)>) {
        let [a, b, c, d] = q;
        let cross = |p: P3, q: P3| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
        // The normal from the unit footprint and end projection, made unit
        // again; the u-direction square to it and to north.
        let normal = unit(cross(unit(sub(a, b)), unit(sub(b, c))));
        let u = unit([normal[2], 0.0, -normal[0]]);
        let origin = [0, 1, 2].map(|i| (a[i] + b[i] + c[i] + d[i]) / 4.0);
        let lp = self.lump(lump, next_lump, AsmClass::PlaneSurface { head: -1, origin, normal, u_direction: u, unknown: [false; 5] }, false);
        let line = |origin: P3, direction: P3| AsmClass::StraightCurve { head: -1, origin, direction, parameter_range: Some((0.0, 1.0)) };
        let ray = |origin: P3, direction: P3| AsmClass::StraightCurve { head: -1, origin, direction: unit(direction), parameter_range: None };
        let [ef, ee, ed, es] = [self.reserve(), self.reserve(), self.reserve(), self.reserve()];
        let [va, vb, vc, vd] = [self.reserve(), self.reserve(), self.reserve(), self.reserve()];
        // Footprint, end projection, daylight, start projection; the loop
        // from the footprint, or from the corner's line.
        let order: [usize; 4] = match trim {
            None => [0, 1, 2, 3],
            Some((true, _)) => [1, 2, 3, 0],
            Some((false, _)) => [3, 0, 1, 2],
        };
        let edges = [ef, ee, ed, es];
        let mut senses = [false, false, true, true];
        if let Some((true, _)) = trim {
            senses[1] = true;
        }
        let co = self.ring(lp, &order.map(|i| edges[i]), &order.map(|i| senses[i]));
        let coedge = |e: usize| co[order.iter().position(|i| *i == e).unwrap()];
        self.edge(ef, va, 0.0, vb, 1.0, coedge(0), line(a, sub(b, a)));
        match trim {
            None => {
                self.edge(ee, vb, 0.0, vc, 1.0, coedge(1), line(b, sub(c, b)));
                self.edge(ed, vd, 0.0, vc, 1.0, coedge(2), line(d, sub(c, d)));
                self.edge(es, va, 0.0, vd, 1.0, coedge(3), line(a, sub(d, a)));
                self.vertex(vc, ed, true, c);
                self.vertex(vd, ed, false, d);
            }
            Some((true, m)) => {
                // ponytail: the corner's line rooted at the corner; the
                // stages root it elsewhere on the line (rule not found).
                self.edge(ee, vc, -dist(b, m), vb, 0.0, coedge(1), ray(b, sub(b, m)));
                self.edge(ed, vd, 0.0, vc, dist(d, m) / dist(d, c), coedge(2), line(d, sub(c, d)));
                self.edge(es, va, 0.0, vd, 1.0, coedge(3), line(a, sub(d, a)));
                self.vertex(vc, ee, false, m);
                self.vertex(vd, ed, false, d);
            }
            Some((false, m)) => {
                self.edge(ee, vb, 0.0, vc, 1.0, coedge(1), line(b, sub(c, b)));
                self.edge(ed, vd, dist(d, m) / dist(d, c), vc, 1.0, coedge(2), line(d, sub(c, d)));
                self.edge(es, va, 0.0, vd, dist(a, m), coedge(3), ray(a, sub(m, a)));
                self.vertex(vc, ed, true, c);
                self.vertex(vd, ed, false, m);
            }
        }
        self.vertex(va, ef, false, a);
        self.vertex(vb, ef, true, b);
    }

    /// An outside corner's cone lump: about the corner `at`, the daylight's
    /// arc from `q1` to `q2` sweeping `sweep` counter-clockwise.
    fn cone(&mut self, lump: i32, next_lump: i32, at: P3, q1: P3, q2: P3, sweep: f64, up: f64) {
        let centre = [at[0], at[1], q1[2]];
        let major = sub(q2, centre);
        let r = major[0].hypot(major[1]);
        let rise = (q1[2] - at[2]).abs();
        let slant = r.hypot(rise);
        let (cos, sin) = (r / slant, rise / slant);
        let v = -slant / r;
        let lp = self.lump(lump, next_lump, AsmClass::ConeSurface {
            head: -1,
            apex: centre,
            axis: [0.0, 0.0, up],
            major_axis: major,
            ratio: 1.0,
            unknown: [false, false],
            cos_angle: cos,
            sin_angle: sin,
            major_radius: r,
            unknown_sense: false,
            v_ranges: [(true, v), (true, 0.0), (true, -sweep), (true, 0.0)],
        }, true);
        // The cone's line at angle `t` about the axis from the major axis,
        // towards the daylight.
        let (mx, my) = (major[0] / r, major[1] / r);
        let generator = |t: f64| {
            let (c, s) = (t.cos(), up * t.sin());
            [r * cos * (c * mx - s * my), r * cos * (c * my + s * mx), up * r * sin]
        };
        let line = |origin: P3, t: f64| AsmClass::StraightCurve { head: -1, origin, direction: generator(t), parameter_range: Some((v, 0.0)) };
        let [g1, g2, arc] = [self.reserve(), self.reserve(), self.reserve()];
        let [vp, v1, v2] = [self.reserve(), self.reserve(), self.reserve()];
        let co = self.ring(lp, &[g1, g2, arc], &[true, false, true]);
        self.edge(g1, vp, v, v1, 0.0, co[0], line(q1, -sweep));
        self.edge(g2, vp, v, v2, 0.0, co[1], line(q2, 0.0));
        self.edge(arc, v1, -sweep, v2, 0.0, co[2], AsmClass::EllipseCurve { head: -1, origin: centre, normal: [0.0, 0.0, up], major_axis: major, ratio: 1.0, unknown: [false, false] });
        self.vertex(vp, g2, false, at);
        self.vertex(v1, arc, false, q1);
        self.vertex(v2, arc, true, q2);
    }

    /// The records in stream order: breadth first from the body, each
    /// record's references in field order, renumbered.
    fn ordered(self) -> Vec<AsmClass> {
        let mut recs = self.0;
        let mut order = vec![0_usize, 1];
        let mut new_of = vec![-1_i32; recs.len()];
        new_of[0] = 0;
        new_of[1] = 1;
        let mut i = 1;
        while i < order.len() {
            let r = order[i];
            for x in links(&mut recs[r]).into_iter().map(|x| *x).collect::<Vec<_>>() {
                if x >= 0 && new_of[x as usize] < 0 {
                    new_of[x as usize] = order.len() as i32;
                    order.push(x as usize);
                }
            }
            i += 1;
        }
        let mut out: Vec<AsmClass> = order.iter().map(|r| recs[*r].clone()).collect();
        for c in &mut out {
            for x in links(c) {
                if *x >= 0 {
                    *x = new_of[*x as usize];
                }
            }
        }
        out
    }
}

/// A record's references, in field order.
fn links(c: &mut AsmClass) -> Vec<&mut i32> {
    match c {
        AsmClass::Body { head, first_lump, tail } => {
            let [t0, t1] = tail;
            vec![head, first_lump, t0, t1]
        }
        AsmClass::Lump { head, next_lump, shell, body } => vec![head, next_lump, shell, body],
        AsmClass::Shell { head, first_face, mid, lump } => {
            let [h0, h1, h2] = head;
            vec![h0, h1, h2, first_face, mid, lump]
        }
        AsmClass::Face { prev, next, first_loop, shell, mid, surface, .. } => vec![prev, next, first_loop, shell, mid, surface],
        AsmClass::Loop { head, first_coedge, face } => {
            let [h0, h1] = head;
            vec![h0, h1, first_coedge, face]
        }
        AsmClass::Coedge { head, next, prev, partner, edge, loop_, pcurve, .. } => vec![head, next, prev, partner, edge, loop_, pcurve],
        AsmClass::Edge { head, start_vertex, end_vertex, coedge, curve, .. } => vec![head, start_vertex, end_vertex, coedge, curve],
        AsmClass::Vertex { head, edge, point, .. } => vec![head, edge, point],
        _ => Vec::new(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A face element's references are counted from its record: what the
    /// writer gives a straight grading's face, an inside corner's and an
    /// outside corner's.
    #[test]
    fn a_face_elements_graph_gives_its_reference_count() {
        let (a, p, b) = ([0.0, 0.0, 10.0], [50.0, 0.0, 10.0], [50.0, 50.0, 10.0]);
        let quad = [a, p, [50.0, 10.0, 15.0], [0.0, 10.0, 15.0]];
        let m = [40.0, 10.0, 15.0];
        let miter = Inner { nodes: vec![m, p], edges: vec![(0x2, 1, 2, 0xA)], entries: vec![(1, 0)] };
        let (q1, q2) = ([50.0, -10.0, 15.0], [60.0, 0.0, 15.0]);
        let arc = Inner { nodes: vec![p, q1, q2], edges: vec![(0x32, 1, 2, 0xA), (0x80_0002, 1, 3, 0xA)], entries: vec![(1, 0)] };
        let mut both = arc.clone();
        both.push(miter.clone());
        let around = Corner::Arc { at: p, q1, q2, sweep: std::f64::consts::FRAC_PI_2 };
        let forms = [
            (Vec::new(), vec![quad], Inner::default()),
            (vec![Corner::Miter(m)], vec![quad, [p, b, [40.0, 50.0, 15.0], [40.0, 0.0, 15.0]]], miter),
            (vec![around], vec![[a, p, q1, [0.0, -10.0, 15.0]], [p, b, [60.0, 50.0, 15.0], q2]], arc),
            (vec![around, Corner::Miter([60.0, 40.0, 15.0])], vec![[a, p, q1, [0.0, -10.0, 15.0]], [p, b, [60.0, 50.0, 15.0], q2], [b, [0.0, 50.0, 10.0], [0.0, 40.0, 15.0], [50.0, 40.0, 15.0]]], both),
        ];
        let g = GradeToDistance {
            feature_line: Handle::NULL,
            group: Handle::NULL,
            criteria: Handle::NULL,
            style: Handle::NULL,
            left: true,
            distance: 10.0,
            slope: 0.5,
            daylight: Vec::new(),
            layer: String::new(),
            user: String::new(),
            now: 1.7e9,
            utc_offset: 0,
            product: "acadrust".into(),
            anchor: [0.0; 3],
        };
        for (corners, quads, inner) in forms {
            let expected = inner.refs();
            let n = Graded {
                keys: [1, 2],
                group_element: 1,
                face_element: 2,
                daylight: 2,
                start_edge: 3,
                end_edge: 4,
                face: 2,
                footprint: 1,
                word: LEFT_WORD,
                quads,
                corners,
                inner,
                length: 100.0,
                anchor: [0.0; 3],
                before: Orders::default(),
            };
            let mut c = Container {
                head: Vec::new(),
                next_key: 3,
                keys: Vec::new(),
                next_element: 3,
                elements: vec![Element { id: 2, kind: 1, bits: Vec::new() }],
                next_node: 1,
                nodes: Vec::new(),
                next_edge: 1,
                edges: Vec::new(),
                next_face: 1,
                faces: Vec::new(),
                rest: Vec::new(),
            };
            c.write(&n, &g);
            assert_eq!(graph_refs(&c.elements[0].bits), Some(expected));
        }
    }
}
