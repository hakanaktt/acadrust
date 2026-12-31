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
//! outside then inside, inside then outside), 2026-12-24; and closed
//! feature lines drawn counter-clockwise, each with its own region grading
//! inside: a rectangle graded outside (right) and inside (left), and an
//! L-shape graded outside, 2026-12-24.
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
//! - A closed footprint: the daylight a closed ring (its start across
//!   from the footprint's, an outside start corner's arc closing it), one
//!   feature line and no projections; the face inside the footprint takes
//!   a new id (and the grading on it, its section counter), the grading's
//!   face the next; its solid's lumps from the start corner's cone, a
//!   segment between two inside corners trimmed at both; graded inside,
//!   the inside face's grading takes the daylight ring's shape (its label
//!   point, extents and elevation).
//!
//! Refused, by name: anything the stages do not show — a footprint that
//! is not a lone feature line of straight segments with free ends and one
//! elevation, a closed footprint drawn clockwise or starting at a right
//! turn, a criteria not of the distance form, a level slope, a container
//! whose element references cannot be placed by their neighbours, or that
//! holds list forms whose references are not known.

use super::super::alignment::KeyValue;
use super::super::bits::Bits;
use super::super::topology::{element, face_graph_size};
use super::grading_edit::{qualified_criteria, CriteriaBody};
use super::grading_entity::{face_skeleton, write_grading, write_grading_refs, GradingSkeleton};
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
    /// The criteria (`AECC_GRADING_CRITERIA`), of the target's form.
    pub criteria: Handle,
    /// The grading style (`AECC_GRADING_STYLE`).
    pub style: Handle,
    /// The fill's grading style, for a target with cut and fill slopes
    /// (an elevation); null otherwise.
    pub fill_style: Handle,
    /// The side: left of the footprint's direction, else right.
    pub left: bool,
    /// What the grading grades to, and at what slopes.
    pub target: GradeTarget,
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
    /// A straight footprint crossing its target (the daylight's middle
    /// point on the footprint, between its ends) parts the grading in two
    /// faces, the second with a marker of its own: where it stands, given
    /// exactly then.
    pub second_anchor: Option<[f64; 3]>,
    /// Graded along part of the footprint only: from and to, along it.
    /// The footprint takes a point (0x430) where the grading ends there.
    /// ponytail: written for an open footprint graded on its right from
    /// its start or a point of it to a point of it (measured); other
    /// ranges are refused.
    pub range: Option<[f64; 2]>,
}

/// What a grading grades to. Slopes are rise over run (2:1 = 0.5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GradeTarget {
    /// A distance, drawing units, above 0, at a slope: above 0 upward,
    /// below 0 downward, not 0.
    Distance { distance: f64, slope: f64 },
    /// An elevation, at the cut slope (up to it) and the fill slope (down
    /// to it), both above 0.
    Elevation { elevation: f64, cut: f64, fill: f64 },
    /// An elevation relative to the footprint's, not 0, at a slope above 0.
    Relative { relative: f64, slope: f64 },
    /// A surface (`AECC_TIN_SURFACE`), at the cut slope (up to it) and the
    /// fill slope (down to it), both above 0.
    Surface { surface: Handle, cut: f64, fill: f64 },
}

/// The copy's key of a surface target (the surface itself is the copy's
/// first reference); the criteria has none.
const SURFACE_KEY: u32 = 0x0F03_3008;

impl GradeTarget {
    /// The criteria's target (key 0x3001).
    fn code(self) -> i32 {
        match self {
            GradeTarget::Surface { .. } => 0,
            GradeTarget::Elevation { .. } => 1,
            GradeTarget::Relative { .. } => 2,
            GradeTarget::Distance { .. } => 3,
        }
    }

    /// A target of cut and fill slopes, whose grading has a fill style.
    fn cut_fill(self) -> bool {
        matches!(self, GradeTarget::Elevation { .. } | GradeTarget::Surface { .. })
    }

    /// The keys a criteria's copy carries, in the copy's key order
    /// (measured): the target's value and slopes, the slope formats (those
    /// the target does not use without value) and the times.
    fn copy_keys(self) -> &'static [u16] {
        match self {
            GradeTarget::Distance { .. } => &[0x3120, 0x3121, 0x1008, 0x1010, 0x3100, 0x101F, 0x3004, 0x3110, 0x3122, 0x101E],
            GradeTarget::Relative { .. } => &[0x3120, 0x3003, 0x3121, 0x1008, 0x1010, 0x3100, 0x101F, 0x3110, 0x3122, 0x101E],
            GradeTarget::Elevation { .. } => &[0x3102, 0x3120, 0x1008, 0x1010, 0x3100, 0x3112, 0x3101, 0x3002, 0x101F, 0x3110, 0x3111, 0x101E],
            GradeTarget::Surface { .. } => &[0x3102, 0x3120, 0x1008, 0x1010, 0x3100, 0x3112, 0x3101, 0x3008, 0x101F, 0x3110, 0x3111, 0x101E],
        }
    }

    /// The values typed, each with the keys that store it.
    fn values(self) -> Vec<(&'static [u16], f64)> {
        match self {
            GradeTarget::Distance { distance, slope } => vec![(&[0x3004], distance), (&[0x3121, 0x3122], slope)],
            GradeTarget::Relative { relative, slope } => vec![(&[0x3003], relative), (&[0x3121, 0x3122], slope)],
            GradeTarget::Elevation { elevation, cut, fill } => vec![(&[0x3002], elevation), (&[0x3101, 0x3102], cut), (&[0x3111, 0x3112], fill)],
            GradeTarget::Surface { cut, fill, .. } => vec![(&[0x3101, 0x3102], cut), (&[0x3111, 0x3112], fill)],
        }
    }

    fn check(self) -> Result<(), DxfError> {
        let fine = match self {
            GradeTarget::Distance { distance, slope } => distance.is_finite() && distance > 0.0 && slope.is_finite() && slope != 0.0,
            GradeTarget::Relative { relative, slope } => relative.is_finite() && relative != 0.0 && slope.is_finite() && slope > 0.0,
            GradeTarget::Elevation { elevation, cut, fill } => elevation.is_finite() && cut.is_finite() && cut > 0.0 && fill.is_finite() && fill > 0.0,
            GradeTarget::Surface { cut, fill, .. } => cut.is_finite() && cut > 0.0 && fill.is_finite() && fill > 0.0,
        };
        if fine { Ok(()) } else { Err(invalid("the target's value or slopes are out of range")) }
    }

    /// The target a criteria copy's keys hold; `surface`, its first
    /// reference.
    fn of(value: impl Fn(u16) -> Option<f64>, surface: Option<Handle>) -> Option<GradeTarget> {
        if let Some(surface) = surface {
            return Some(GradeTarget::Surface { surface, cut: value(0x3101)?, fill: value(0x3111)? });
        }
        Some(match (value(0x3004), value(0x3003), value(0x3002)) {
            (Some(distance), _, _) => GradeTarget::Distance { distance, slope: value(0x3122)? },
            (_, Some(relative), _) => GradeTarget::Relative { relative, slope: value(0x3122)? },
            (_, _, Some(elevation)) => GradeTarget::Elevation { elevation, cut: value(0x3101)?, fill: value(0x3111)? },
            _ => return None,
        })
    }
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
/// A key without value; a source key's flag of a slope format the
/// criteria's target does not use.
const NO_VALUE: u32 = 0x4000_0000;
const UNUSED: u32 = 0x40_0000;

/// Adds a grading by Grade to Distance from `g.feature_line` (see the
/// module) and returns the grading's handle.
pub fn add_grading_to_distance(doc: &mut CadDocument, g: &GradeToDistance) -> Result<Handle, DxfError> {
    add_grading_to_distance_as(doc, g, None)
}

/// A grading record as it was taken back (see
/// [`remove_grading_to_distance_keeping`]): its record, its feature lines
/// and grading, and its criteria copy.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptRecord {
    record: GradeToDistance,
    entities: Vec<EntityType>,
    copy: (Handle, ObjectType),
    /// Where its block listed each of its entities: the handle listed
    /// before it.
    listed: Vec<(Handle, Option<Handle>)>,
    /// Its criteria copy's place in its criteria.
    slot: CopySlot,
    /// The records its taking back rewrote (its site's container, its
    /// criteria, the face it held): each as it was and as it was left.
    objects: Vec<(Handle, ObjectType, ObjectType)>,
    held: Option<(Handle, EntityType, EntityType)>,
}

/// A criteria copy's id and name, and where its criteria listed them and
/// its reference.
#[derive(Debug, Clone, PartialEq)]
struct CopySlot {
    id: i32,
    name: String,
    first_at: usize,
    ref_at: usize,
    string_at: usize,
}

/// Whether `a` and `b` write the same grading: alike but for who writes it
/// and when, their points within a thousandth (a record made elsewhere
/// solves its daylight to a few millionths), a closed daylight's start
/// given again at its end or not.
fn same_record(a: &GradeToDistance, b: &GradeToDistance) -> bool {
    let near = |p: &[f64; 3], q: &[f64; 3]| p.iter().zip(q).all(|(x, y)| (x - y).abs() <= 1e-3);
    let plain = |g: &GradeToDistance| GradeToDistance { daylight: Vec::new(), anchor: [0.0; 3], second_anchor: None, user: String::new(), now: 0.0, utc_offset: 0, product: String::new(), ..g.clone() };
    let open = |d: &[[f64; 3]]| match d {
        [first, .., last] if near(first, last) => d.len() - 1,
        _ => d.len(),
    };
    let (n, m) = (open(&a.daylight), open(&b.daylight));
    plain(a) == plain(b)
        && n == m
        && a.daylight[..n].iter().zip(&b.daylight[..m]).all(|(p, q)| near(p, q))
        && near(&a.anchor, &b.anchor)
        && match (&a.second_anchor, &b.second_anchor) {
            (Some(p), Some(q)) => near(p, q),
            (p, q) => p.is_none() && q.is_none(),
        }
}

/// The handles a grading to distance takes of its own: its criteria copy,
/// its new feature lines (the daylight's, then the start's and end's
/// projections) and the grading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GradingHandles {
    pub copy: Handle,
    pub lines: Vec<Handle>,
    pub grading: Handle,
}

/// [`add_grading_to_distance`], the grading taking `handles` (those
/// [`remove_grading_to_distance_keeping`] gave back) when they are all free
/// and as many feature lines as it makes; new handles otherwise.
pub fn add_grading_to_distance_as(doc: &mut CadDocument, g: &GradeToDistance, handles: Option<&GradingHandles>) -> Result<Handle, DxfError> {
    g.target.check()?;
    // The same record taken back is written from its own digits (its
    // daylight as it was solved), who writes it and when the caller's.
    let same = handles
        .and_then(|k| doc.civil_kept_records.iter().find(|r| r.copy.0 == k.copy))
        .filter(|r| same_record(&r.record, g))
        .map(|r| GradeToDistance { user: g.user.clone(), now: g.now, utc_offset: g.utc_offset, product: g.product.clone(), ..r.record.clone() });
    let g = same.as_ref().unwrap_or(g);
    // Written back as it was onto the records as its taking back left them
    // (nothing changed them since), those records go back as they were:
    // their own digits and stamps.
    let mut restore: Vec<(Handle, Result<ObjectType, EntityType>)> = match (same.is_some(), handles.and_then(|k| doc.civil_kept_records.iter().find(|r| r.copy.0 == k.copy))) {
        (true, Some(r)) => r
            .objects
            .iter()
            .filter(|(h, _, after)| doc.objects.get(h) == Some(after))
            .map(|(h, was, _)| (*h, Ok(was.clone())))
            .chain(r.held.iter().filter(|(h, _, after)| doc.get_entity(*h).is_some_and(|e| same_but_image(e, after))).map(|(h, was, _)| (*h, Err(was.clone()))))
            .collect(),
        _ => Vec::new(),
    };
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
    let cut_fill = g.target.cut_fill();
    if cut_fill != (g.fill_style != Handle::NULL) || cut_fill && object(doc, g.fill_style).is_none_or(|o| o.dxf_name != "AECC_GRADING_STYLE") {
        return Err(invalid("the fill style is a grading style exactly when the target has cut and fill slopes"));
    }
    let (source, body) = qualified_criteria(doc, g.criteria)?;
    let key = |id: u16| body.keys.iter().find(|(k, _)| k & 0xFFFF == u32::from(id)).map(|(_, v)| v.clone());
    if key(0x3001) != Some(KeyValue::Long(g.target.code())) || g.target.copy_keys().iter().any(|k| *k != 0x3008 && key(*k).is_none()) {
        return Err(invalid("the criteria is not of the target's form the stages show (its target and the keys its copy carries)"));
    }
    // The container, its footprint edge and the new topology.
    let (data, start, end) = fields_of(&c).ok_or_else(|| invalid("the container's record is not one this crate reads"))?;
    let mut s = Container::parse(data, start, end).ok_or_else(|| invalid("the container's lists do not read"))?;
    let session = doc.civil_session_edges.contains(&(container.value(), edge));
    let faces_before: Vec<i32> = s.faces.iter().map(|x| x.id).collect();
    let drawn: Vec<i32> = doc.civil_session_edges.iter().filter(|(c, e)| *c == container.value() && *e != edge).map(|x| x.1).collect();
    let marks = Marks {
        drawn,
        graded: doc.civil_session_graded.iter().filter(|(c, _)| *c == container.value()).map(|x| x.1).collect(),
        ends: c.element_heads().unwrap_or_default().iter().filter(|h| h.kind == 1 && h.words[5] != 0).map(|h| h.words[5]).collect(),
    };
    let new = s.grade(edge, g, session, &marks)?;
    // The handles, in the application's order: the copy, the daylight,
    // start and end feature lines (a closed footprint's daylight alone),
    // the grading.
    let free = |h: &Handle| *h != Handle::NULL && !doc.objects.contains_key(h) && doc.get_entity(*h).is_none();
    let kept = handles.filter(|k| {
        let mut all: Vec<Handle> = k.lines.iter().copied().chain([k.copy, k.grading]).collect();
        let n = all.len();
        all.sort_by_key(|h| h.value());
        all.dedup();
        k.lines.len() == new.new_edges().len() && all.len() == n && all.iter().all(free)
    });
    // The record as it was taken back, when written again from the same.
    let taken = kept.and_then(|k| doc.civil_kept_records.iter().find(|r| r.copy.0 == k.copy).cloned());
    let as_was = taken.clone().filter(|r| same_record(&r.record, g));
    // Written again under its handles with its criteria and target as
    // they were (its footprint or daylight changed): its criteria copy
    // goes back as it was, and so does the criteria listing it while
    // nothing changed it since (measured: a footprint's new elevations
    // leave both records as they were).
    let criteria_as_was = taken.clone().filter(|r| as_was.is_none() && r.record.criteria == g.criteria && r.record.target == g.target);
    let criteria_back = criteria_as_was.as_ref().and_then(|r| r.objects.iter().find(|(h, _, after)| *h == g.criteria && doc.objects.get(h) == Some(after))).map(|(h, was, _)| (*h, was.clone()));
    let (copy, lines, grading) = match kept {
        Some(k) => (k.copy, k.lines.clone(), k.grading),
        None => {
            let copy = doc.allocate_handle();
            let lines: Vec<Handle> = new.new_edges().iter().map(|_| doc.allocate_handle()).collect();
            (copy, lines, doc.allocate_handle())
        }
    };
    // The feature lines, the grading and the face it held name edges and
    // faces by the container's ids. Those come out as they were only while
    // the container is the one the taking back left: a feature line drawn
    // since, or a neighbour not written again, shifts them.
    let ids_kept = as_was.is_some() && restore.iter().any(|(h, _)| *h == container);
    restore.retain(|(h, _)| ids_kept || as_was.is_some() && *h == g.criteria);
    // The container's references.
    let refs = refs_of(&c).ok_or_else(|| invalid("the container's references do not read"))?;
    // A closed footprint's inside face: the grading it holds (its graph
    // face's second reference) names its new id.
    // ponytail: a renamed face beside an open footprint keeps its holder.
    let renumber = match new.renamed {
        Some((old, id)) if new.start_edge == 0 => {
            let i = faces_before.iter().position(|x| *x == old).ok_or_else(|| invalid("the footprint's inside face is missing"))?;
            let at = refs.len().checked_sub(2 * (faces_before.len() - i) - 1).ok_or_else(|| invalid("the container's references are fewer than its lists take"))?;
            match Handle::new(refs[at].1) {
                Handle::NULL => lone_holder(doc, site, &refs).map(|h| (h, None, id)),
                h => Some((h, Some(old), id)),
            }
        }
        _ => None,
    };
    // An erased grading lets go of the inside's holder (the face's
    // reference cleared, measured); grading the footprint again takes it
    // back.
    // A grading on the inside of a closed footprint leaves the inside face
    // the daylight's ring: its own grading takes the ring's shape.
    let inner_shape = match renumber {
        Some(_) if new.inward => {
            let e = s.edges.iter().find(|e| e.id == new.daylight).ok_or_else(|| invalid("the daylight edge is missing"))?;
            let mut ring = Vec::new();
            for v in &e.vertices {
                let n = s.nodes.iter().find(|n| n.id == v.node).ok_or_else(|| invalid("a daylight node is missing"))?;
                ring.push(([n.x, n.y, n.z], v.bulge));
            }
            Some(ring_shape(&ring)?)
        }
        _ => None,
    };
    let mut refs = s.place_refs(doc, refs, &new, container, copy, g, &lines, grading)?;
    if let Some((held, None, id)) = renumber {
        let i = s.faces.iter().position(|x| x.id == id).ok_or_else(|| invalid("the footprint's inside face is missing"))?;
        let at = refs.len() + 1 - 2 * (s.faces.len() - i);
        refs[at].1 = held.value();
    }
    let strings = c.decode().strings;
    let bits = s.write(&new, g);
    // The criteria copy and its criteria.
    write_copy(doc, &source, &body, copy, g, taken.as_ref().map(|t| &t.slot), as_was.is_none())?;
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
    for (h, e) in lines.iter().zip(new.new_edges()) {
        write_feature_line(doc, common(*h), "", e, container, 0)?;
    }
    let (parcel, label_style) = sibling_refs(doc, site);
    let skeleton = GradingSkeleton {
        head_bits: face_skeleton().head_bits,
        k: if new.split.is_some() { 2 } else { 1 },
        section_counters: [Some(new.face), new.split.map(|s| s.face)].into_iter().flatten().map(|f| i16::try_from(f).ok().ok_or_else(|| invalid("the graph face id does not fit a short"))).collect::<Result<_, _>>()?,
        second_point: new.split.and(g.second_anchor),
        // The run: the footprint's edge and the group element (the second
        // stage tells the edge from the face element).
        run: [1, i16::try_from(edge).ok().ok_or_else(|| invalid("the footprint edge does not fit a short"))?, i16::try_from(new.group_element).ok().ok_or_else(|| invalid("the element id does not fit a short"))?],
        texts: vec![String::new(), String::new(), "<[67326721(2449)]> : <[67112990(2449)]>".into()],
    };
    write_grading(doc, common(grading), parcel, label_style, &skeleton, new.anchor)?;
    add_group_member(doc, g.group, grading)?;
    rewrite_object(doc, container, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    if let Some((held, old, id)) = renumber {
        super::grading_entity::refit_face_grading(doc, held, old, id, inner_shape.as_ref())?;
    }
    // The all-or-nothing backstop: the container reads back with the new
    // grading and its edges.
    let back = super::site::site_gradings(doc, container);
    if !back.iter().any(|x| x.grading == grading && x.daylight_edge == new.daylight && x.footprint_edge == edge) {
        return Err(invalid("the graded container does not read back with the new grading"));
    }
    doc.civil_session_graded.extend(new.new_edges().into_iter().map(|e| (container.value(), e)));
    if let Some(as_was) = as_was {
        for e in as_was.entities {
            if let Some(at) = doc.get_entity_mut(e.common().handle) {
                // On a container changed since, its ids are written anew,
                // its drawn image (the same lines) kept.
                match ids_kept {
                    true => *at = e,
                    false => at.common_mut().graphic_data.clone_from(&e.common().graphic_data),
                }
            }
        }
        doc.objects.insert(as_was.copy.0, as_was.copy.1);
    }
    if let Some(r) = criteria_as_was {
        doc.objects.insert(r.copy.0, r.copy.1);
        if let Some((h, was)) = criteria_back {
            doc.objects.insert(h, was);
        }
    }
    // The drawn boxes of the lines and the grading written: each line's
    // own, the grading's over its footprint and its daylight (measured).
    // Written back onto the container as the taking back left it, they
    // are as they were.
    if !ids_kept {
        let points = |doc: &CadDocument, h: Handle| super::site::feature_line_vertices(doc, h).map(|v| v.iter().map(|x| (x.point, x.bulge)).collect::<Vec<_>>());
        for h in &lines {
            if let Some(p) = points(doc, *h) {
                let (lo, hi) = super::box_graphic::feature_line_box(&p, false, true);
                super::box_graphic::draw_box(doc, *h, lo, hi);
            }
        }
        if let Some(p) = points(doc, g.feature_line) {
            // The footprint's box, its lines' (their arcs) and its daylight.
            let mut corners = vec![];
            for p in std::iter::once(p).chain(lines.iter().filter_map(|h| points(doc, *h))) {
                let (lo, hi) = super::box_graphic::feature_line_box(&p, false, false);
                corners.extend([lo, hi]);
            }
            if let Some((lo, hi)) = super::box_graphic::extents(g.daylight.iter().map(|p| crate::types::Vector3::new(p[0], p[1], p[2])).chain(corners)) {
                super::box_graphic::draw_box(doc, grading, lo, hi);
            }
        }
    }
    for (h, was) in restore {
        match was {
            Ok(o) => {
                doc.objects.insert(h, o);
            }
            Err(e) => {
                if let Some(at) = doc.get_entity_mut(h) {
                    // Its box as the footprint's edit drew it.
                    let image = at.common().graphic_data.clone();
                    *at = e;
                    at.common_mut().graphic_data = image;
                }
            }
        }
    }
    // Written again under its handles: its entities go back where its
    // block listed them, so the drawing order stays.
    if let Some(taken) = taken {
        if let Some(r) = doc.block_records.iter_mut().find(|r| r.handle == space) {
            for (h, before) in taken.listed {
                let Some(from) = r.entity_handles.iter().position(|x| *x == h) else { continue };
                r.entity_handles.remove(from);
                // First in the listing, after the one before it, or (that
                // one gone) where it was.
                let to = match before {
                    None => 0,
                    Some(b) => r.entity_handles.iter().position(|x| *x == b).map_or(from, |i| i + 1),
                };
                r.entity_handles.insert(to, h);
            }
        }
    }
    Ok(grading)
}

/// What a grading tells apart in the container's other edges: the feature
/// lines drawn this session (`drawn`), the edges gradings wrote this
/// session (`graded`), and the gradings' end projections (`ends`).
#[derive(Default)]
struct Marks {
    drawn: Vec<i32>,
    graded: Vec<i32>,
    ends: Vec<i32>,
}

/// The criteria a site's grading was made with (the set's criteria its
/// criteria copy was taken from), whatever the grading's form. The copy
/// is the second reference of a key (the references the container's keys
/// take, in key order): of its first face's opening key when that key is
/// of the plain form, so a grading that shares its footprint with others
/// (each along a range of it) gives its own; otherwise (a face opening on
/// a cut/fill crossing's key) of its footprint's first key. `None` when
/// `grading` is not a site's grading or neither key holds a criteria
/// copy.
pub fn grading_criteria_of(doc: &CadDocument, grading: Handle) -> Option<Handle> {
    let (container, (footprint, opening)) = doc.objects.iter().filter(|(_, o)| matches!(o, ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE")).find_map(|(h, _)| {
        super::site::grading_face_key(doc, *h, grading).map(|k| (*h, k))
    })?;
    let c = object(doc, container)?;
    let (data, start, end) = fields_of(c)?;
    let parsed = Container::parse(data, start, end)?;
    let refs = refs_of(c)?;
    let copy_of = |key: i32| {
        let mut at = 0;
        for k in &parsed.keys {
            if k.key == key {
                return object(doc, Handle::new(refs.get(at + 1)?.1)).filter(|o| o.dxf_name == "AECC_GRADING_CRITERIA");
            }
            at += key_refs(k.form)?;
        }
        None
    };
    let plain = parsed.keys.iter().any(|k| k.key == opening && k.form == 22);
    let first = parsed.edges.iter().find(|e| e.id == footprint).and_then(|e| e.lists[0].first().copied());
    plain.then(|| copy_of(opening)).flatten().or_else(|| first.and_then(copy_of)).map(|copy| copy.owner)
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
        at += key_refs(k.form)?;
    }
    let copy = object(doc, Handle::new(refs.get(at + 1)?.1)).filter(|o| o.dxf_name == "AECC_GRADING_CRITERIA")?;
    let (d, s0, e0) = fields_of(copy)?;
    let body = CriteriaBody::parse(d, s0, e0)?;
    let value = |id: u16| match body.keys.iter().find(|(k, _)| k & 0xFFFF == u32::from(id)) {
        Some((_, KeyValue::Double(v))) => Some(*v),
        _ => None,
    };
    let surface = body.keys.iter().any(|(k, _)| *k == SURFACE_KEY).then(|| copy.typed_handles().first().map(|r| Handle::new(r.0))).flatten();
    let target = GradeTarget::of(value, surface)?;
    let topology = c.topology()?;
    // The edges' nodes, as the writer takes them: an arc's ends, not its
    // tessellation.
    let points = |id: i32| {
        let i = topology.edge_ids.iter().position(|e| *e == id)?;
        Some(topology.edges.get(i)?.iter().map(|v| crate::types::Vector3::new(v.point.x, v.point.y, v.z)).collect::<Vec<_>>())
    };
    let foot = points(site.footprint_edge)?;
    let day = match shared_daylight(doc, container, grading, &topology) {
        Some(day) => day,
        None => points(site.daylight_edge)?,
    };
    let (a, b, d0) = (foot.first()?, foot.get(1)?, day.first()?);
    let left = (b.x - a.x) * (d0.y - a.y) - (b.y - a.y) * (d0.x - a.x) > 0.0;
    Some(GradeToDistance {
        feature_line,
        group,
        criteria: copy.owner,
        style: site.cut_style,
        fill_style: site.fill_style,
        left,
        target,
        daylight: day.iter().map(|p| [p.x, p.y, p.z]).collect(),
        layer,
        user: String::new(),
        now: 0.0,
        utc_offset: 0,
        product: String::new(),
        anchor: super::grading_entity::grading_anchor(doc, grading)?,
        second_anchor: super::grading_entity::grading_second_anchor(doc, grading),
        range: range_of(&parsed, fp, site.daylight_edge),
    })
}

/// The daylight of a grading that keeps more than one face (its daylight
/// line runs into another grading's): its own daylight pieces and, of the
/// other grading's daylight line, the stretch between the nodes its own
/// edges reach (a piece's ends, a projection's far end; measured: w1, v2),
/// joined end to end and run to its end projection's far end. `None` for
/// a grading with one face.
fn shared_daylight(doc: &CadDocument, container: Handle, grading: Handle, topology: &crate::classes::aec::civil::Topology) -> Option<Vec<crate::types::Vector3>> {
    let all = super::site::site_grading_faces(doc, container);
    let faces: Vec<_> = all.iter().filter(|f| f.grading == grading).collect();
    if faces.len() < 2 {
        return None;
    }
    let edge = |id: i32| topology.edge_ids.iter().position(|e| *e == id && id != 0).map(|i| &topology.edges[i]);
    let shared = |d: i32| all.iter().any(|f| f.grading != grading && f.daylight_edge == d);
    let mut pieces: Vec<Vec<&crate::classes::aec::civil::TopologyVertex>> = Vec::new();
    let mut reached = Vec::new();
    let mut taken = Vec::new();
    for f in &faces {
        for p in [f.start_edge, f.end_edge] {
            if let Some(v) = edge(p).and_then(|e| e.last()) {
                reached.push(v.node);
            }
        }
        // Its faces round a crossing keep one daylight line: taken once.
        if f.daylight_edge != 0 && !shared(f.daylight_edge) && !taken.contains(&f.daylight_edge) {
            taken.push(f.daylight_edge);
            let e = edge(f.daylight_edge)?;
            reached.extend([e.first()?.node, e.last()?.node]);
            pieces.push(e.iter().collect());
        }
    }
    for f in faces.iter().filter(|f| f.daylight_edge != 0 && shared(f.daylight_edge)) {
        if taken.contains(&f.daylight_edge) {
            continue;
        }
        taken.push(f.daylight_edge);
        let e = edge(f.daylight_edge)?;
        let at: Vec<usize> = e.iter().enumerate().filter(|(_, v)| reached.contains(&v.node)).map(|(i, _)| i).collect();
        let (from, to) = (*at.iter().min()?, *at.iter().max()?);
        if to > from {
            pieces.push(e[from..=to].iter().collect());
        }
    }
    // Joined end to end, from the piece no other runs into.
    let end = faces.iter().find_map(|f| edge(f.end_edge).and_then(|e| e.last()).map(|v| v.node));
    let mut line: Vec<&crate::classes::aec::civil::TopologyVertex> = pieces.pop()?;
    while !pieces.is_empty() {
        let (first, last) = (line.first()?.node, line.last()?.node);
        let k = pieces.iter().position(|p| [p.first().map(|v| v.node), p.last().map(|v| v.node)].iter().any(|n| *n == Some(first) || *n == Some(last)))?;
        let mut p = pieces.remove(k);
        if p.first()?.node == last {
            line.extend(p.into_iter().skip(1));
        } else if p.last()?.node == last {
            p.reverse();
            line.extend(p.into_iter().skip(1));
        } else if p.last()?.node == first {
            p.pop();
            p.extend(line);
            line = p;
        } else {
            p.reverse();
            p.pop();
            p.extend(line);
            line = p;
        }
    }
    if end.is_some_and(|n| line.first().is_some_and(|v| v.node == n)) {
        line.reverse();
    }
    Some(line.into_iter().map(|v| crate::types::Vector3::new(v.point.x, v.point.y, v.z)).collect())
}

/// A grading's range along its footprint, when it grades part of it:
/// points of the footprint (0x430) off the daylight bound it; one alone,
/// graded from the footprint's start (its first point's sides differ) or
/// to its end.
fn range_of(parsed: &Container, fp: &Edge, daylight: i32) -> Option<[f64; 2]> {
    let day: Vec<i32> = parsed.edges.iter().find(|e| e.id == daylight)?.vertices.iter().map(|v| v.node).collect();
    let at: Vec<usize> = fp.vertices.iter().enumerate().filter(|(_, v)| v.flags & !0x30 == 0x400 && !day.contains(&v.node)).map(|(i, _)| i).collect();
    let xy = |v: &Vertex| parsed.nodes.iter().find(|n| n.id == v.node).map(|n| (n.x, n.y));
    let along = |to: usize| -> Option<f64> { (1..=to).map(|i| Some({ let ((x0, y0), (x1, y1)) = (xy(&fp.vertices[i - 1])?, xy(&fp.vertices[i])?); (x1 - x0).hypot(y1 - y0) })).sum() };
    match at.as_slice() {
        [a, b] => Some([along(*a)?, along(*b)?]),
        [a] => Some(if fp.vertices[0].left != fp.vertices[0].right { [0.0, along(*a)?] } else { [along(*a)?, along(fp.vertices.len() - 1)?] }),
        _ => None,
    }
}

/// Sets a site grading's styles, as its properties do: the cut style and
/// the fill style (`AECC_GRADING_STYLE`). Only the site container's
/// references to them change (measured). A grading without a fill style
/// (its target has one slope) keeps none: `fill_style` must then be null.
pub fn set_grading_styles(doc: &mut CadDocument, grading: Handle, style: Handle, fill_style: Handle) -> Result<(), DxfError> {
    let is_style = |h: Handle| object(doc, h).is_some_and(|o| o.dxf_name == "AECC_GRADING_STYLE");
    let container = doc
        .objects
        .iter()
        .filter(|(_, o)| matches!(o, ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE"))
        .find_map(|(h, _)| super::site::site_gradings(doc, *h).into_iter().any(|x| x.grading == grading).then_some(*h))
        .ok_or_else(|| invalid("the grading is not a site's grading"))?;
    let c = object(doc, container).ok_or_else(|| invalid("the site container is missing"))?.clone();
    let mut refs = refs_of(&c).ok_or_else(|| invalid("the container's references do not read"))?;
    // The grading's block: style, fill style or null, group, grading.
    let at = (2..refs.len())
        .find(|&i| refs[i].1 == grading.value() && i >= 3 && object(doc, Handle::new(refs[i - 1].1)).is_some_and(|o| o.dxf_name == "AECC_GRADING_GROUP"))
        .ok_or_else(|| invalid("the container does not reference the grading's group block"))?
        - 3;
    if !is_style(style) || (refs[at + 1].1 == 0) != (fill_style == Handle::NULL) || fill_style != Handle::NULL && !is_style(fill_style) {
        return Err(invalid("the styles are not grading styles, or a fill style is given for a grading without one"));
    }
    refs[at].1 = style.value();
    refs[at + 1].1 = fill_style.value();
    let (data, start, end) = fields_of(&c).ok_or_else(|| invalid("the container's record is not one this crate reads"))?;
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let strings = c.decode().strings;
    rewrite_object(doc, container, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })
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
    remove_grading_to_distance_keeping(doc, grading, g).map(|_| ())
}

/// [`remove_grading_to_distance`], giving back the handles the grading
/// held, for [`add_grading_to_distance_as`] to write it again under them.
pub fn remove_grading_to_distance_keeping(doc: &mut CadDocument, grading: Handle, g: &GradeToDistance) -> Result<GradingHandles, DxfError> {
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
    let mut before = Container::parse(data, start, end).ok_or_else(|| invalid("the container's lists do not read"))?;
    // An erased grading's vacant entries go (none is referenced).
    before.drop_vacant();
    let refs = refs_of(&c).ok_or_else(|| invalid("the container's references do not read"))?;
    let fp = before.edges.iter().find(|e| e.id == edge).cloned().ok_or_else(|| invalid("the footprint's edge is gone"))?;
    let closed = fp.flags & 1 != 0;
    // Two keys, or three round a crossing (its key between the ends').
    let (k0, split_key, k1, ge) = match (fp.lists[0].as_slice(), fp.lists[1].as_slice()) {
        (&[k0, k1], &[ge]) => (k0, 0, k1, ge),
        (&[k0, km, k1], &[ge]) => (k0, km, k1, ge),
        _ => return Err(invalid("the footprint's edge does not name two keys (three round a crossing) and one group")),
    };
    let split = split_key != 0;
    let first = fp.vertices.first().ok_or_else(|| invalid("the footprint's edge has no points"))?;
    let daylight = before.edges.iter().find(|e| e.id == site.daylight_edge).ok_or_else(|| invalid("the daylight edge is gone"))?;
    // Along a range the face is beside its points alone.
    let beside = fp.vertices.iter().find(|v| v.left != v.right).unwrap_or(first);
    let (face, mut outside) = if g.left { (beside.left, beside.right) } else { (beside.right, beside.left) };
    // Round a closed footprint: the face inside it (its new id) beyond the
    // daylight when graded inward, else behind the footprint; the island
    // the other.
    let point_of = |id: i32| before.nodes.iter().find(|n| n.id == id).map(|n| [n.x, n.y, n.z]).ok_or_else(|| invalid("a footprint node is missing"));
    let ring_ids: Vec<i32> = fp.vertices.iter().map(|v| v.node).collect();
    let ring_points = ring_ids.iter().map(|id| point_of(*id)).collect::<Result<Vec<_>, _>>()?;
    let n = ring_points.len();
    let ccw = (0..n).map(|j| ring_points[j][0] * ring_points[(j + 1) % n][1] - ring_points[(j + 1) % n][0] * ring_points[j][1]).sum::<f64>() > 0.0;
    let inward = closed && g.left == ccw;
    let mut inside = 0;
    if closed {
        let day_first = daylight.vertices.first().ok_or_else(|| invalid("the daylight edge has no points"))?;
        let behind = if g.left { first.right } else { first.left };
        let beyond = if g.left { day_first.left } else { day_first.right };
        (inside, outside) = if inward { (beyond, behind) } else { (behind, beyond) };
    }
    let day_nodes: Vec<i32> = daylight.vertices.iter().map(|v| v.node).collect();
    if day_nodes.len() < 2 || day_nodes.windows(2).any(|w| w[1] != w[0] + 1) {
        return Err(invalid("the daylight edge is not the consecutive nodes this writer gives"));
    }
    let (start_node, end_node) = (day_nodes[0], day_nodes[day_nodes.len() - 1]);
    // An open footprint ending on other edges (see `Touch`): the edges its
    // ends meet besides the grading's own; between two faces when both do
    // and the daylight's far side is not the face behind it (the left one
    // renamed, see `Container::grade`).
    let own = [site.daylight_edge, site.start_edge, site.end_edge, edge];
    let meets = |id: i32| before.edges.iter().any(|e| !own.contains(&e.id) && e.vertices.iter().any(|x| x.node == id));
    let touches = if closed { [false, false] } else { [meets(ring_ids[0]), meets(ring_ids[n - 1])] };
    let touching = touches[0] || touches[1];
    let far = daylight.vertices.first().map_or(0, |x| if g.left { x.left } else { x.right });
    let two_faced = touches[0] && touches[1] && far != outside;
    // The renamed face's id again: the last free one below it (the face
    // the footprint's own drawing parted off, measured on two pads).
    // ponytail: the application's own take-back is not measured.
    let renamed_back = match two_faced {
        true => (2..face - 1).rev().find(|id| before.faces.iter().all(|x| x.id != *id)).ok_or_else(|| invalid("the container has no free face id below the renamed face's"))?,
        false => 0,
    };
    let unname = |x: i32| if two_faced && x == face - 1 { renamed_back } else { x };
    let graded_old = unname(far);
    // A range's points: the nodes given just before the daylight's.
    let range_nodes: Vec<i32> = fp.vertices.iter().filter(|v| g.range.is_some() && v.flags & !0x30 == 0x400 && (v.node == start_node - 1 || v.node == start_node - 2)).map(|v| v.node).collect();
    let range_count = g.range.map_or(0, |[from, _]| 1 + usize::from(from > 0.0));
    if range_nodes.len() != range_count {
        return Err(invalid("the grading's range does not end at points of its footprint given with it"));
    }
    let range_node = range_nodes.iter().min().copied();
    let lines_made = if closed { 1 } else { 3 };
    let projections = if closed { site.start_edge == 0 && site.end_edge == 0 && inside == face - 1 } else { site.start_edge == site.daylight_edge + 1 && site.end_edge == site.daylight_edge + 2 };
    // The grading's ids the last of those still listed: an erased
    // grading's may follow them (its keys, elements, nodes and edges gone,
    // the inside of its closed footprint kept under its new id).
    let last_edge = site.daylight_edge + lines_made - 1;
    let (last_key, last_element, last_face) = if split { (k1 + 1, ge + 2, face + 1) } else { (k1, ge + 1, face) };
    let after = before.keys.iter().any(|k| k.key > last_key)
        || before.elements.iter().any(|e| e.id > last_element)
        || before.nodes.iter().any(|n| n.id > end_node)
        || before.edges.iter().any(|e| e.id > last_edge);
    let ids = (k1 == k0 + 1 && projections)
        && (!split || split_key == k1 + 1 && !closed)
        && !after
        && before.next_key > last_key
        && before.next_element > last_element
        && before.next_node > end_node
        && before.next_edge > last_edge
        && before.next_face > last_face;
    if !ids {
        return Err(invalid("the grading's ids are not the last the container gave (something was added after it)"));
    }
    // The container before the grading.
    let mut back = before.clone();
    let fe = ge + 1;
    let faces_of: Vec<i32> = if split { vec![fe, fe + 1] } else { vec![fe] };
    let removed: Vec<i32> = [site.daylight_edge, site.start_edge, site.end_edge].into_iter().filter(|x| *x != 0).collect();
    back.keys.retain(|k| k.key != k0 && k.key != k1 && k.key != split_key);
    back.elements.retain(|e| e.id != ge && !faces_of.contains(&e.id));
    back.nodes.retain(|n| !day_nodes.contains(&n.id) && !range_nodes.contains(&n.id));
    back.edges.retain(|e| !removed.contains(&e.id));
    back.faces.retain(|x| x.id != face && x.id != last_face);
    // A closed footprint's inside face goes back to an id it had: its old
    // one is kept nowhere, so the first free one (the ids name the face
    // and its grading's section only).
    // ponytail: the application's own take-back of a closed footprint's
    // grading is not measured; it may keep another id.
    // A loop entering the ring's start with the face on the ring's left
    // comes in by its last segment, on its right by its first.
    let start_entry = |on_left: bool| if on_left { entry_rank(ring_points[0], ring_points[n - 1], ring_points[1]) } else { entry_rank(ring_points[0], ring_points[1], ring_points[n - 1]) };
    let restored = if closed {
        let id = (2..inside).find(|id| before.faces.iter().all(|x| x.id != *id)).ok_or_else(|| invalid("the container has no free face id below its inside face's"))?;
        let at = back.faces.iter().position(|x| x.id == inside).ok_or_else(|| invalid("the footprint's inside face is gone"))?;
        back.faces[at].id = id;
        back.faces[at].id2 = id;
        // The inside's loop as a ring's own: at its start drawn
        // counter-clockwise, at its last point clockwise (measured).
        if inward {
            back.faces[at].loops = vec![if ccw { (ring_ids[0], start_entry(true)) } else { (ring_ids[n - 1], entry_rank(ring_points[n - 1], ring_points[0], ring_points[n - 2])) }];
        }
        id
    } else {
        0
    };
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
    let bucket = hash_bucket(back.elements.len());
    back.elements.sort_by_key(|e| bucket(e.id));
    let node_ids: Vec<i32> = back.nodes.iter().map(|n| n.id).collect();
    for (i, n) in back.nodes.iter_mut().enumerate() {
        n.next = node_ids.get(i + 1).copied().unwrap_or(0);
    }
    let a = first.node;
    for e in &mut back.edges {
        if e.id == edge {
            // A crossing's point goes with the daylight's.
            e.vertices.retain(|v| !day_nodes.contains(&v.node) && !range_nodes.contains(&v.node));
            let ring = e.vertices.len() - usize::from(!closed);
            // A closed ring's inside on its left drawn counter-clockwise,
            // on its right clockwise.
            let (l, r) = if two_faced {
                if g.left { (graded_old, unname(outside)) } else { (unname(outside), graded_old) }
            } else if !closed {
                (outside, outside)
            } else if ccw {
                (restored, outside)
            } else {
                (outside, restored)
            };
            for v in &mut e.vertices[..ring] {
                (v.left, v.right) = (l, r);
                v.flags &= !0x70;
            }
            e.lists = Default::default();
        } else if touching {
            // A touched edge: the daylight's points go, the touched points'
            // marks too, the grading's face is the one it was graded in.
            e.vertices.retain(|v| !day_nodes.contains(&v.node));
            for v in &mut e.vertices {
                if v.node == ring_ids[0] && touches[0] || v.node == ring_ids[n - 1] && touches[1] {
                    v.flags &= !0x2040;
                }
                let [l, r] = [v.left, v.right].map(|x| if x == face { graded_old } else { unname(x) });
                (v.left, v.right) = (l, r);
            }
        }
    }
    if two_faced {
        if let Some(x) = back.faces.iter_mut().find(|x| x.id == face - 1) {
            (x.id, x.id2) = (renamed_back, renamed_back);
        }
    }
    // A face entered at a daylight's point enters by the footprint again,
    // with it on the right.
    if touching {
        let (l, r) = back.edges.iter().find(|e| e.id == edge).and_then(|e| e.vertices.first()).map(|v| (v.left, v.right)).unwrap_or_default();
        let by_left = back.leaving(ring_ids[n - 1], ring_ids[n - 2]);
        let by_right = back.leaving(ring_ids[0], ring_ids[1]);
        for x in &mut back.faces {
            for e in &mut x.loops {
                if day_nodes.contains(&e.0) {
                    *e = if x.id == l { by_left } else if x.id == r { by_right } else { None }.ok_or_else(|| invalid("a face beside a touched footprint enters at the daylight"))?;
                }
            }
        }
    }
    // A range from a point of the footprint left the island as it was.
    let island_kept = range_count == 2;
    if let Some(island) = back.faces.iter_mut().find(|x| x.id == outside).filter(|_| !island_kept && !touching) {
        let left_by = if inward || !closed && g.left { a } else if closed { start_node } else { end_node };
        if let Some(l) = island.loops.iter_mut().find(|l| l.0 == left_by) {
            *l = (a, if closed { start_entry(!ccw) } else { 0 });
        }
    }
    (back.next_key, back.next_element, back.next_node, back.next_edge, back.next_face) = (k0, ge, range_node.unwrap_or(start_node), site.daylight_edge, if closed { inside } else { face - i32::from(two_faced) });
    // The references before the grading: the keys' copy, the group block,
    // the new edges' feature lines and the graph face's grading go; the
    // face's four go from where grading again puts them.
    let mut key_at = 0;
    let mut key_refs = Vec::new();
    for k in &before.keys {
        let n = self::key_refs(k.form).ok_or_else(|| invalid("the container keeps an elevation key form whose references are not measured"))?;
        if k.key == k0 || k.key == k1 {
            key_refs.extend([key_at, key_at + 1]);
        } else if k.key == split_key {
            key_refs.push(key_at);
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
        if x.id == face || x.id == last_face {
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
    if lines.len() != removed.len() {
        return Err(invalid("the container does not reference the grading's feature lines"));
    }
    let mut before_kept = Orders::of(&before).without(&[k0, k1, split_key], &[ge, fe, fe + 1], &removed, &[face, last_face]);
    before_kept.faces.iter_mut().filter(|x| closed && x.0 == inside).for_each(|x| x.0 = restored);
    before_kept.faces.iter_mut().filter(|x| two_faced && x.0 == face - 1).for_each(|x| x.0 = renamed_back);
    // The grading the inside face holds (its graph face's second reference).
    let held = before.faces.iter().position(|x| closed && x.id == inside).map(|i| Handle::new(refs[elements_end + 2 * before.edges.len() + 2 * i + 1].1)).filter(|h| *h != Handle::NULL);
    let kept = |extra: &[usize]| -> Vec<Ref> { refs.iter().enumerate().filter(|(i, _)| !drop.contains(i) && !extra.contains(i)).map(|(_, r)| *r).collect() };
    let same = |x: &[Ref], y: &[Ref]| x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.1 == q.1 && p.0 == q.0);
    // The check: the container before, graded again, is the container now.
    let session = fp.flags & READ_EDGE == 0;
    let mut again = back.clone();
    let planned = again.grade(edge, g, session, &Marks::default())?;
    let _: Vec<bool> = again.write(&planned, g);
    let parts = planned.face_parts(&g.daylight);
    if parts.iter().map(|p| p.element).ne(faces_of.iter().copied()) {
        return Err(invalid("the container is not the form this writer grades (graded again, its faces differ)"));
    }
    let face_same = parts.iter().all(|part| {
        let prefix = {
            let mut o = Vec::new();
            head(&mut o, part.element, 1, planned.word, [part.keys[0], part.keys[1], planned.daylight, edge, part.ends[0], part.ends[1], again.face_word(edge, g, &part.daylight)]);
            o.extend([false, false]);
            bs(&mut o, 2);
            o
        };
        let face_bits = |x: &Container| x.elements.iter().find(|e| e.id == part.element).map(|e| e.bits.clone()).unwrap_or_default();
        let (was, now) = (face_bits(&before), face_bits(&again));
        let mut doubles = Vec::new();
        let suffix = planned.tail_of(&mut doubles, 0, part.around, part.range);
        let read = [1, 2].map(|r| planned.tail_of(&mut Vec::new(), r, part.around, part.range));
        // The doubles the corner gives (the daylight's corner points, the
        // arc's bulge) as near as the application's own arithmetic: within
        // 1e-9; every other bit as written (the face as read may have been
        // rewritten in a later session).
        [&was, &now].iter().all(|v| v.len() > prefix.len() + suffix.len() && v.starts_with(&prefix) && [&suffix, &read[0], &read[1]].iter().any(|s| ends_near(v, s, &doubles)))
    });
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
        && again.elements.iter().zip(&before.elements).all(|(p, q)| p.id == q.id && (faces_of.contains(&p.id) || p == q));
    if !(lists_same && face_same) {
        return Err(invalid("the container is not the form this writer grades (graded again, its lists differ)"));
    }
    // Past a face an erased grading kept.
    // ponytail: graded again, such a footprint takes face ids past it, not
    // the ones it had.
    back.next_face = back.next_face.max(back.faces.iter().map(|x| x.id + 1).max().unwrap_or(0));
    // The face's four references and its graph's nulls: where grading
    // again puts them.
    let block = 4 + planned.inner.refs();
    // Where each face's block may start: its two container references,
    // its projections' (the container, or null), its graph's nulls.
    let starts = |ends: [i32; 2]| -> Vec<usize> {
        let end = |e: i32| if e == 0 { 0 } else { container.value() };
        (key_at..elements_end.saturating_sub(block - 1))
            .filter(|&i| (i..i + block).all(|k| !drop.contains(&k)) && (i..i + 2).all(|k| refs[k].1 == container.value()) && refs[i + 2].1 == end(ends[0]) && refs[i + 3].1 == end(ends[1]) && (i + 4..i + block).all(|k| refs[k].1 == 0))
            .collect()
    };
    let firsts = starts(parts[0].ends);
    let seconds: Vec<Option<usize>> = match parts.get(1) {
        Some(p) => starts(p.ends).into_iter().map(Some).collect(),
        None => vec![None],
    };
    let mut found = None;
    'search: for i in &firsts {
        for j in &seconds {
            let mut gone: Vec<usize> = (*i..i + block).collect();
            if let Some(j) = j {
                if (*j..j + block).any(|k| gone.contains(&k)) {
                    continue;
                }
                gone.extend(*j..j + block);
            }
            let without = kept(&gone);
            let Some(without) = move_refs(&without, &before_kept, &Orders::of(&back)) else { continue };
            let placed = again.place_refs(doc, without.clone(), &planned, container, copy, g, &lines, grading)?;
            let Some(placed) = move_refs(&placed, &Orders::of(&again), &Orders::of(&before)) else { continue };
            if same(&placed, &refs) {
                found = Some(without);
                break 'search;
            }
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
    let first_at = body.first.iter().position(|v| *v == copy_id).unwrap_or(0);
    body.first.retain(|v| *v != copy_id);
    let mut source_refs = refs_of(&source).ok_or_else(|| invalid("the criteria's references do not read"))?;
    let ref_at = source_refs.iter().position(|r| r.1 == copy.value()).unwrap_or(0);
    source_refs.retain(|r| r.1 != copy.value());
    let mut strings = source.decode().strings;
    let name = copied.decode().strings.first().cloned().unwrap_or_default();
    let string_at = strings.iter().skip(2).position(|t| *t == name).map_or(2, |i| i + 2);
    if let Some(i) = strings.iter().skip(2).position(|t| *t == name) {
        strings.remove(i + 2);
    }
    let slot = CopySlot { id: copy_id, name, first_at, ref_at, string_at };
    // The changes: the grading and its membership first (refused whole),
    // then the rest.
    let owner = doc.get_entity(grading).map(|e| e.common().owner_handle);
    let listing: Vec<Handle> = doc.block_records.iter().find(|r| Some(r.handle) == owner).map(|r| r.entity_handles.clone()).unwrap_or_default();
    // In the listing's order, so each goes back after the one before it.
    let listed = listing.iter().enumerate().filter(|(_, h)| lines.contains(h) || **h == grading).map(|(i, h)| (*h, i.checked_sub(1).map(|j| listing[j]))).collect();
    let kept = KeptRecord {
        record: g.clone(),
        entities: lines.iter().chain([&grading]).filter_map(|h| doc.get_entity(*h).cloned()).collect(),
        copy: (copy, doc.objects.get(&copy).cloned().ok_or_else(|| invalid("the keys' criteria copy is gone"))?),
        listed,
        slot,
        objects: Vec::new(),
        held: None,
    };
    let objects_was: Vec<(Handle, ObjectType)> = [container, source.handle].into_iter().filter_map(|h| doc.objects.get(&h).map(|o| (h, o.clone()))).collect();
    let held_was = held.and_then(|h| doc.get_entity(h).map(|e| (h, e.clone())));
    super::grading_edit::remove_grading(doc, grading)?;
    doc.civil_kept_records.retain(|r| r.copy.0 != copy);
    doc.civil_kept_records.push(kept);
    for h in &lines {
        doc.remove_entity(*h);
    }
    doc.objects.remove(&copy);
    rewrite_object(doc, source.handle, |w| body.write(w), Body { refs: source_refs, strings })?;
    let bits = back.emit();
    let strings = c.decode().strings;
    rewrite_object(doc, container, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs: refs_back, strings })?;
    doc.civil_session_faces.insert(container.value());
    // The inside face's grading names its id again, and, graded inside, it
    // takes the footprint's shape again.
    if let Some(held) = held {
        let shape = match g.left {
            true => {
                let mut ring = Vec::new();
                for id in &ring_ids {
                    let p = point_of(*id)?;
                    ring.push((p, None));
                }
                Some(ring_shape(&ring)?)
            }
            false => None,
        };
        super::grading_entity::refit_face_grading(doc, held, Some(inside), restored, shape.as_ref())?;
    }
    let objects: Vec<_> = objects_was.into_iter().filter_map(|(h, was)| doc.objects.get(&h).map(|now| (h, was, now.clone()))).collect();
    let held = held_was.and_then(|(h, was)| doc.get_entity(h).map(|now| (h, was, now.clone())));
    if let Some(r) = doc.civil_kept_records.iter_mut().find(|r| r.copy.0 == copy) {
        r.objects = objects;
        r.held = held;
    }
    Ok(GradingHandles { copy, lines, grading })
}

/// The label point, extents and mean elevation of the face a closed ring
/// of points (each with the bulge of the segment from it) bounds.
fn ring_shape(ring: &[([f64; 3], Option<f64>)]) -> Result<super::grading_entity::FaceShape, DxfError> {
    let points: Vec<_> = ring.iter().map(|(p, b)| (crate::types::Vector2::new(p[0], p[1]), *b)).collect();
    let elevations: Vec<f64> = ring.iter().map(|(p, _)| p[2]).collect();
    let a = super::arrangement::build(&[super::arrangement::Input { path: &points, elevations: &elevations, closed: true, feature_line: true, lot_line: false }]).map_err(invalid)?;
    let face = a.faces.get(1).ok_or_else(|| invalid("the ring closes no face"))?;
    // ponytail: arcs come flattened, so a ring with arcs gets extents a
    // little inside its own.
    let outline: Vec<_> = face.outline().into_iter().flatten().collect();
    let extents = outline.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |e, p| [e[0].min(p.x), e[1].min(p.y), e[2].max(p.x), e[3].max(p.y)]);
    Ok(super::grading_entity::FaceShape { label: [face.label.x, face.label.y], extents, z: elevations.iter().sum::<f64>() / elevations.len().max(1) as f64 })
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
/// One written again under its handle (`slot`) keeps its id, name and
/// places; one written back as it was (not `typed`) leaves the criteria's
/// typed values.
fn write_copy(doc: &mut CadDocument, source: &crate::classes::ToolsetObject, body: &CriteriaBody, copy: Handle, g: &GradeToDistance, slot: Option<&CopySlot>, typed: bool) -> Result<(), DxfError> {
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
    let (id, name) = match slot {
        Some(s) => (s.id, s.name.clone()),
        None => ((top + 1) | i32::MIN, (names + 1).to_string()),
    };
    let stamp = ((g.now + 11_644_473_600.0) * 1.0e7).round() as u64;
    let mut keys = Vec::new();
    let values = g.target.values();
    for &want in g.target.copy_keys() {
        if want == 0x3008 {
            keys.push((SURFACE_KEY, KeyValue::None));
            continue;
        }
        let Some((k, v)) = body.keys.iter().find(|(k, _)| k & 0xFFFF == u32::from(want)) else {
            return Err(invalid("the criteria lacks a key its copy carries"));
        };
        let value = match want {
            0x3100 | 0x3110 | 0x3120 if k & UNUSED != 0 => {
                keys.push((k | NO_VALUE, KeyValue::None));
                continue;
            }
            0x101E | 0x101F => KeyValue::Raw(stamp),
            _ => match values.iter().find(|(ks, _)| ks.contains(&want)) {
                Some((_, x)) => KeyValue::Double(*x),
                None => v.clone(),
            },
        };
        keys.push((*k, value));
    }
    let copied = CriteriaBody { head: id, first: Vec::new(), second: Vec::new(), tail_bit: body.tail_bit, tail: body.tail.clone(), keys };
    put_object(doc, "AECC_GRADING_CRITERIA", copy, source.handle, Vec::new(), |w| copied.write(w), Body {
        refs: match g.target {
            GradeTarget::Surface { surface, .. } => vec![soft_pointer(surface.value()), soft_pointer(0)],
            _ => vec![soft_pointer(0)],
        },
        strings: vec![name.clone(), String::new(), g.user.clone(), g.user.clone()],
    })?;
    // The criteria: the copy first in its derived ids, references and
    // names; the typed values its own (the stages' criteria keep the last
    // typed values).
    let mut b = body.clone();
    for (ks, x) in values.into_iter().filter(|_| typed) {
        b.set_value_keys(ks, x);
    }
    b.first.insert(slot.map_or(0, |s| s.first_at.min(b.first.len())), id);
    let mut refs = refs_of(source).ok_or_else(|| invalid("the criteria's references do not read"))?;
    refs.insert(slot.map_or(0, |s| s.ref_at.min(refs.len())), soft_owner(copy.value()));
    let mut strings = source.decode().strings;
    if strings.len() < 2 {
        return Err(invalid("the criteria's names do not read"));
    }
    strings.insert(slot.map_or(2, |s| s.string_at.clamp(2, strings.len())), name);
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
    let closed = e.flags & 1 != 0;
    // An end projection's first point as a later session marks it (one
    // from a range's end, 0x12, too).
    if let Some(first) = e.vertices.first_mut().filter(|v| v.flags & !0x50 == 0x22 || v.flags == 0x12) {
        first.flags |= 0x50;
    }
    if let Some(last) = e.vertices.last_mut() {
        last.flags &= !8;
        // A closed daylight's last point, as a later grading marks it.
        if closed && (last.flags == 0x22 || last.flags == 0x10F_0022) {
            last.flags |= 0x10;
        }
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
        // The count word: the low three bits of byte 12 and byte 13 (`48 fe`
        // → `49 06` on the stages, past the byte).
        if raw.len() < 14 || raw[12] & 0xF8 != 0x48 || u16::from(raw[12] & 7) << 8 | u16::from(raw[13]) > 0x7FF - 8 {
            return Err(invalid("the group's record is not the short form with members the stages show"));
        }
        let tail = raw.len() - handle_bits / 8;
        let chunk = (0..handle_bits / 24).map(|k| tail + k * 3).rfind(|&at| raw[at] == 0x42 && u64::from(raw[at + 1]) << 8 | u64::from(raw[at + 2]) == last).ok_or_else(|| invalid("the group's handle stream does not hold its last member as a 24-bit chunk"))?;
        let count = u16::from_be_bytes([raw[12], raw[13]]) + 8;
        raw[12..14].copy_from_slice(&count.to_be_bytes());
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
    /// The edge list's vacant slots (a member that left keeps its slot as
    /// a lone 2), by their place among all slots.
    vacant: Vec<usize>,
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
    /// A closed footprint's inside face, and the new id it takes.
    renamed: Option<(i32, i32)>,
    /// Graded on the side of a closed footprint's inside.
    inward: bool,
    footprint: i32,
    word: i32,
    /// Per footprint segment, its face before the corners trim it:
    /// segment start and end, the end's and the start's offset.
    quads: Vec<[[f64; 3]; 4]>,
    /// The footprint's corners in order, the one between each segment and
    /// the next (a closed footprint's start corner last).
    corners: Vec<Corner>,
    inner: Inner,
    /// Where the face starts and ends along the footprint.
    start: f64,
    length: f64,
    anchor: [f64; 3],
    /// Where the footprint crosses the target, parting the face in two.
    split: Option<Split>,
    /// The keys (with their reference counts), edges and graph faces in
    /// the container's order before: a list that adds a bucket is ordered
    /// anew, and its references move with it (see [`move_refs`]).
    before: Orders,
}

/// Where a straight footprint crosses its grading's target: the daylight
/// meets the footprint there, a node of both, and parts the face in two
/// (measured: a sloped footprint graded to a surface). The second face
/// takes a key of its own at the point, a face element and a graph face.
#[derive(Debug, Clone, Copy)]
struct Split {
    at: [f64; 3],
    chainage: f64,
    key: i32,
    face_element: i32,
    face: i32,
}

/// A container's keys, elements, edges and graph faces in list order,
/// each with its reference count (an element's: a group's six, a face's
/// four and its graph's).
#[derive(Debug, Clone, Default)]
struct Orders {
    keys: Vec<(i32, usize)>,
    elements: Vec<(i32, usize)>,
    edges: Vec<(i32, usize)>,
    faces: Vec<(i32, usize)>,
}

impl Orders {
    fn of(c: &Container) -> Self {
        Orders {
            keys: c.keys.iter().map(|k| (k.key, key_refs(k.form).unwrap_or(1))).collect(),
            elements: c.elements.iter().map(|e| (e.id, element_refs(e).unwrap_or(4))).collect(),
            edges: c.edges.iter().map(|e| (e.id, 2)).collect(),
            faces: c.faces.iter().map(|x| (x.id, 2)).collect(),
        }
    }

    /// Without the keys, elements, edges and faces named.
    fn without(&self, keys: &[i32], elements: &[i32], edges: &[i32], faces: &[i32]) -> Self {
        let keep = |l: &[(i32, usize)], gone: &[i32]| l.iter().filter(|x| !gone.contains(&x.0)).copied().collect();
        Orders { keys: keep(&self.keys, keys), elements: keep(&self.elements, elements), edges: keep(&self.edges, edges), faces: keep(&self.faces, faces) }
    }
}

/// The references of a container whose keys, edges and graph faces are
/// listed in the order `from` gives, moved to the order `to` gives (the
/// same entries): the keys' from the start, the edges' and faces' at the
/// end, the elements' between them (moved only when their order changes).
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
    let elements = refs.get(keys_end..elements_end)?;
    if from.elements.iter().map(|x| x.0).eq(to.elements.iter().map(|x| x.0)) {
        out.extend_from_slice(elements);
    } else {
        out.extend(moved(elements, &from.elements, &to.elements)?);
    }
    out.extend(moved(&refs[elements_end..edges_end], &from.edges, &to.edges)?);
    out.extend(moved(&refs[edges_end..], &from.faces, &to.faces)?);
    Some(out)
}

/// `a` and `b` the same but for their drawn image.
fn same_but_image(a: &EntityType, b: &EntityType) -> bool {
    let (mut a, mut b) = (a.clone(), b.clone());
    a.common_mut().graphic_data = None;
    b.common_mut().graphic_data = None;
    a == b
}

/// A site's face grading no graph face of its container holds, if it is
/// the only one (the holder an erased grading let go of).
// ponytail: with two or more let go of, which face each held is not
// measured; none is taken back.
fn lone_holder(doc: &CadDocument, site: Handle, refs: &[Ref]) -> Option<Handle> {
    let mut found = doc.entities().filter_map(|e| match e {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING" && a.typed_handles().iter().map(|r| r.0).eq([0, site.value(), 0, 0].into_iter().chain(a.typed_handles().get(4).map(|r| r.0))) && a.typed_handles().len() == 5 => Some(x.common.handle),
            _ => None,
        },
        _ => None,
    }).filter(|h| refs.iter().all(|r| r.1 != h.value()));
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// The references an elevation key takes, by its form: none for a vacant
/// one (an erased grading's, form 25).
fn key_refs(form: i32) -> Option<usize> {
    match form {
        22 => Some(2),
        24 => Some(1),
        25 => Some(0),
        _ => None,
    }
}

/// The references an element takes: a group's six, a face's four and its
/// graph's, none for a vacant one (an erased grading's, kind 4).
fn element_refs(e: &Element) -> Option<usize> {
    match e.kind {
        2 => Some(6),
        1 => Some(4 + graph_refs(&e.bits)?),
        4 => Some(0),
        _ => None,
    }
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
        // Nodes and edges stored in hash order by id (as the container's
        // lists; in id order below eight); each node names the next
        // stored, the first after the count.
        let hashed = |n: i32| {
            let bucket = hash_bucket(n as usize);
            let mut order: Vec<i32> = (1..=n).collect();
            order.sort_by_key(|id| bucket(*id));
            order
        };
        let order = hashed(n);
        bl(&mut o, n + 1);
        bl(&mut o, n);
        bl(&mut o, order.first().copied().unwrap_or(0));
        for (i, id) in order.iter().enumerate() {
            for v in self.nodes[*id as usize - 1] {
                doubles.push(o.len());
                bd(&mut o, v);
            }
            o.extend([false, true, false]);
            bl(&mut o, order.get(i + 1).copied().unwrap_or(0));
        }
        bl(&mut o, self.edges.len() as i32 + 1);
        bl(&mut o, self.edges.len() as i32);
        for id in hashed(self.edges.len() as i32) {
            let (flags, from, to, end) = self.edges[id as usize - 1];
            for x in [0, id, 0x30, 2, 0, 0, flags, from, 1, 1, 2, end, to, 0, 0, 0, 0, 0, 0] {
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
    /// The new edges: the daylight, and an open footprint's start and end
    /// projections.
    fn new_edges(&self) -> Vec<i32> {
        [self.daylight, self.start_edge, self.end_edge].into_iter().filter(|x| *x != 0).collect()
    }

    /// The face elements: each with its head's keys and end projections,
    /// its daylight's points, its parts (see `quads`), the face elements
    /// before and after it and where it starts and ends along the
    /// footprint. One, or two either side of a crossing.
    fn face_parts(&self, daylight: &[[f64; 3]]) -> Vec<FacePart> {
        let [k0, k1] = self.keys;
        let Some(s) = self.split else {
            return vec![FacePart { element: self.face_element, keys: [k0, k1], ends: [self.start_edge, self.end_edge], daylight: daylight.to_vec(), quads: self.quads.clone(), around: [0, 0], range: [self.start, self.length] }];
        };
        let [a, b, c, d] = self.quads[0];
        vec![
            FacePart { element: self.face_element, keys: [k0, s.key], ends: [self.start_edge, 0], daylight: daylight[..2].to_vec(), quads: vec![[a, s.at, s.at, d]], around: [0, s.face_element], range: [self.start, s.chainage] },
            FacePart { element: s.face_element, keys: [s.key, k1], ends: [0, self.end_edge], daylight: daylight[1..].to_vec(), quads: vec![[s.at, b, c, s.at]], around: [self.face_element, 0], range: [s.chainage, self.length] },
        ]
    }

    /// The face element after its solid: its graph, parent, the face
    /// elements `around` it (0 for none) and its `range` along the
    /// footprint; noting where its graph's doubles start; `read` above 0,
    /// as a later session rewrites it: its graph's edges without their
    /// session mark (0x8 on their end flags), and at 2 its entries ranked
    /// first too, every edge from a node entered past its first marked
    /// 0x80 (seen on an L footprint graded inward, after another grading's
    /// erase).
    fn tail_of(&self, doubles: &mut Vec<usize>, read: u8, around: [i32; 2], range: [f64; 2]) -> Vec<bool> {
        let mut inner = self.inner.clone();
        if read > 0 {
            inner.edges.iter_mut().for_each(|e| e.3 &= !8);
        }
        if read > 1 {
            for (node, k) in &mut inner.entries {
                if *k != 0 {
                    *k = 0;
                    inner.edges.iter_mut().filter(|e| e.1 == *node).for_each(|e| e.0 |= 0x80);
                }
            }
        }
        let mut o = inner.bits_with(doubles);
        bl(&mut o, self.group_element);
        bl(&mut o, around[0]);
        bl(&mut o, around[1]);
        bd(&mut o, range[0]);
        bd(&mut o, range[1]);
        o
    }
}

/// Where a range cuts an open footprint (see [`GradeToDistance::range`]):
/// the segment its start point is on (none from the footprint's start),
/// the first footprint point after that, the segment its end point is on,
/// the footprint point past that and the range's start along it.
#[derive(Debug, Clone, Copy)]
struct Cut {
    start: Option<usize>,
    lo: usize,
    end: usize,
    beyond: [f64; 3],
    from: f64,
}

/// An open footprint's end on another edge (a point of it: a feature
/// line drawn to it, measured on a pad's edge): the projection from it
/// runs along that edge when the daylight's point there lies inside one of
/// the edge's segments either side of it (`on`: the one after it in the
/// edge's order, or the one before), the daylight's point a new point of
/// the edge; else it leaves the edge.
#[derive(Debug, Clone, Copy)]
struct Touch {
    edge: i32,
    node: i32,
    on: Option<bool>,
}

/// The new edge that closes a grading's face (see `Container::grade`).
#[derive(Debug, Clone, Copy)]
enum Closing {
    Daylight,
    Start,
    End,
}

/// One face element of a grading (see [`Graded::face_parts`]).
struct FacePart {
    element: i32,
    keys: [i32; 2],
    ends: [i32; 2],
    daylight: Vec<[f64; 3]>,
    quads: Vec<[[f64; 3]; 4]>,
    around: [i32; 2],
    range: [f64; 2],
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
    /// Without the vacant keys, elements and edge slots an erased grading
    /// leaves (none of them referenced): the application drops them when
    /// it next writes the container, its ids going on from where they were.
    fn drop_vacant(&mut self) {
        self.keys.retain(|k| k.form != 25);
        self.elements.retain(|e| e.kind != 4);
        self.vacant.clear();
    }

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
        let mut vacant = Vec::new();
        for slot in 0..b.bit_long()? {
            match b.bit_long()? {
                2 => {
                    vacant.push(slot as usize);
                    continue;
                }
                0 => {}
                _ => return None,
            }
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
        let s = Container { head, next_key, keys, next_element, elements, next_node, nodes, next_edge, edges, vacant, next_face, faces, rest };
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
        bl(&mut o, (self.edges.len() + self.vacant.len()) as i32);
        let mut slot = 0;
        for e in &self.edges {
            while self.vacant.contains(&slot) {
                bl(&mut o, 2);
                slot += 1;
            }
            slot += 1;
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
        for _ in slot..self.edges.len() + self.vacant.len() {
            bl(&mut o, 2);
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
    fn grade(&mut self, edge: i32, g: &GradeToDistance, session: bool, marks: &Marks) -> Result<Graded, DxfError> {
        self.drop_vacant();
        let at = self.edges.iter().position(|e| e.id == edge).ok_or_else(|| invalid("the container keeps no edge of the feature line"))?;
        let fp = self.edges[at].clone();
        let v = &fp.vertices;
        let count = v.len();
        // A closed footprint (a ring, no end point) parts the face inside it
        // (on its left) from the one outside; an open one lies in one face.
        let closed = fp.flags & 1 != 0;
        let (mut inside, mut outside) = v.first().map_or((0, 0), |x| (x.left, x.right));
        let ring = if closed { count } else { count.saturating_sub(1) };
        if count < 2 + usize::from(closed) {
            return Err(invalid("the footprint is not a lone feature line of straight segments (the stages' forms)"));
        }
        // An open footprint's start or end may be a point of one other
        // edge (a feature line drawn to it): see [`Touch`].
        let ids: Vec<i32> = v.iter().map(|x| x.node).collect();
        let meeting = |id: i32| -> Vec<usize> { self.edges.iter().enumerate().filter(|(_, e)| e.id != edge && e.vertices.iter().any(|x| x.node == id)).map(|(i, _)| i).collect() };
        let ends_on = [meeting(ids[0]), meeting(ids[count - 1])];
        let inner_met = if closed { ids.iter().any(|id| !meeting(*id).is_empty()) } else { ids[1..count - 1].iter().any(|id| !meeting(*id).is_empty()) };
        if inner_met || ends_on.iter().any(|t| t.len() > 1) {
            return Err(invalid("the footprint's points meet other edges (the stages grade a free feature line, or an open one ending on one other edge)"));
        }
        let touches = [!ends_on[0].is_empty(), !ends_on[1].is_empty()];
        let touching = touches[0] || touches[1];
        let lone = count >= 2 + usize::from(closed)
            && v[0].kind == 0
            && (closed || v[count - 1].kind == 2)
            // 0xC0 on its last point: a grading round it was erased.
            && v[1..ring].iter().all(|x| x.kind == 0 && x.flags & !0x30 == 0x2 || closed && x.flags & !0xF0 == 0x2 && x.node == v[count - 1].node)
            && v[..ring].iter().all(|x| x.left == inside && x.right == outside)
            // Between two faces only from one edge to another.
            && (closed || inside == outside || touches[0] && touches[1])
            && fp.flags & !READ_EDGE == FEATURE_LINE_EDGE | i32::from(closed)
            // The 0x30 marks: set on a feature line drawn or touched in the
            // session that saved it too, not only on a graded one; a start
            // on another edge without 0x80.
            && v[0].flags & !0x30 == if touches[0] { 0x2 } else { 0x82 }
            && fp.lists.iter().all(|l| l.is_empty());
        if !lone {
            return Err(invalid("the footprint is not a lone feature line of straight segments (the stages' forms)"));
        }
        // Between two faces: the one on its left takes a new id (as a
        // closed footprint's inside does), the grading's face the next.
        // ponytail: measured with the newer face on the left; which of the
        // two (the left, the newer) is renamed is not told apart.
        let two_faced = !closed && inside != outside;
        let mut points = Vec::new();
        for id in &ids {
            let n = self.nodes.iter().find(|n| n.id == *id).ok_or_else(|| invalid("a footprint node is missing"))?;
            points.push([n.x, n.y, n.z]);
        }
        // A closed footprint may slope (its daylight rising with it), and a
        // straight one; an open one of corners is graded level (the stages'
        // forms).
        if !closed && count > 2 && points.iter().any(|p| p[2] != points[0][2]) {
            return Err(invalid("the footprint is not level (the stages grade a level open feature line)"));
        }
        // Graded along part of an open footprint: planned as that part
        // alone, the footprint taking a point where the part starts or ends
        // between its points.
        let mut cut = None;
        if let Some([from, to]) = g.range {
            let mut chain = vec![0.0];
            for j in 1..count {
                chain.push(chain[j - 1] + (points[j][0] - points[j - 1][0]).hypot(points[j][1] - points[j - 1][1]));
            }
            let length = chain[count - 1];
            // ponytail: measured on the right, from the start to a point or
            // between two points; other ranges are refused.
            if closed || g.left || !(0.0 <= from && from < to && to < length) {
                return Err(invalid("a grading along part of its footprint is written on the right of an open one, ending before the footprint's end"));
            }
            let at = |c: f64| -> Result<(usize, [f64; 3]), DxfError> {
                let j = (0..count - 1).find(|j| chain[*j] < c && c < chain[j + 1]).ok_or_else(|| invalid("a grading's range ends at a point of its footprint"))?;
                let (p, q, k) = (points[j], points[j + 1], (c - chain[j]) / (chain[j + 1] - chain[j]));
                Ok((j, [p[0] + k * (q[0] - p[0]), p[1] + k * (q[1] - p[1]), p[2] + k * (q[2] - p[2])]))
            };
            let start = if from > 0.0 { Some(at(from)?) } else { None };
            let (j_end, end) = at(to)?;
            let lo = start.map_or(0, |(j, _)| j + 1);
            let mut planned: Vec<[f64; 3]> = start.map(|x| x.1).into_iter().collect();
            planned.extend(&points[lo..=j_end]);
            planned.push(end);
            cut = Some(Cut { start: start.map(|x| x.0), end: j_end, lo, beyond: points[j_end + 1], from });
            points = planned;
        }
        let real_ring = ring;
        let (count, ring) = (points.len(), points.len() - usize::from(!closed));
        // The segments: point j to the next, round to the start when closed.
        let segs = ring;
        let pt = |j: usize| points[j % count];
        let span = |p: [f64; 3], q: [f64; 3]| (q[0] - p[0]).hypot(q[1] - p[1]);
        if (0..segs).any(|j| span(pt(j), pt(j + 1)) <= 0.0) {
            return Err(invalid("a footprint segment has no length"));
        }
        let length: f64 = (0..segs).map(|j| span(pt(j), pt(j + 1))).sum();
        let unit = |p: [f64; 3], q: [f64; 3]| {
            let k = span(p, q);
            [(q[0] - p[0]) / k, (q[1] - p[1]) / k]
        };
        let dir = |j: usize| unit(pt(j), pt(j + 1));
        let turn = |i: usize| {
            let (u1, u2) = (dir((i + segs - 1) % segs), dir(i));
            u1[0] * u2[1] - u1[1] * u2[0]
        };
        // The daylight, as the caller solved it, in its edge's order: open,
        // from across the footprint's start to across its end; closed, from
        // across the start round to it (its start again at its end or not).
        let ring_given;
        let given = match g.daylight.as_slice() {
            [first, .., last] if closed && first == last => {
                ring_given = g.daylight[..g.daylight.len() - 1].to_vec();
                &ring_given
            }
            _ => &g.daylight,
        };
        let (Some(&d), Some(&c)) = (given.first(), given.last()) else {
            return Err(invalid("the daylight has no points"));
        };
        if !given.iter().flatten().all(|v| v.is_finite()) || given.windows(2).any(|w| w[0][0] == w[1][0] && w[0][1] == w[1][1]) {
            return Err(invalid("the daylight's points must be distinct finite points"));
        }
        // A straight footprint crossing its target: the daylight's middle
        // point on the footprint, between its ends.
        let crossing = match (closed, count, given.as_slice()) {
            (false, 2, [_, m, _]) => {
                let (a, b) = (points[0], points[1]);
                let k = span(a, *m) / span(a, b);
                (k > 1e-9 && k < 1.0 - 1e-9 && (span(a, *m) + span(*m, b) - span(a, b)).abs() <= 1e-6).then_some((*m, span(a, *m)))
            }
            _ => None,
        };
        if count == 2 && given.len() != 2 && crossing.is_none() {
            return Err(invalid("the daylight of a footprint of two points has two points (three when it crosses the target, the middle on the footprint)"));
        }
        // ponytail: measured on the left only; the right's loop entries are
        // not known.
        if crossing.is_some() && (!g.left || g.second_anchor.is_none() || g.range.is_some()) {
            return Err(invalid("a grading crossing its target is written on the left of its footprint, its second face's marker given"));
        }
        // Ending on other edges: where the daylight's points meet them.
        // ponytail: measured on straight footprints graded whole; a range
        // or a crossing from such an end is refused.
        if touching && (cut.is_some() || crossing.is_some()) {
            return Err(invalid("a grading along part of its footprint, or crossing its target, is written on a footprint ending on no other edge"));
        }
        // The daylight's first and last node ids (see `day_ids` below).
        let start_node_hint = self.next_node;
        let end_node_hint = self.next_node + given.len() as i32 - 1;
        let touched = {
            let touch = |end: usize, day: [f64; 3]| -> Option<Touch> {
                let e = &self.edges[*ends_on[end].first()?];
                let node = ids[if end == 0 { 0 } else { count - 1 }];
                let shut = e.flags & 1 != 0;
                let ring = e.vertices.len();
                let i = e.vertices[..ring].iter().position(|x| x.node == node)?;
                let at = |k: usize| self.nodes.iter().find(|n| n.id == e.vertices[k].node).map(|n| [n.x, n.y]);
                let p = at(i)?;
                // The daylight's point strictly inside the straight segment
                // from the point to its neighbour `k`.
                let lies = |k: Option<usize>, from: usize| {
                    k.and_then(at).is_some_and(|q| {
                        let (u, w) = ([q[0] - p[0], q[1] - p[1]], [day[0] - p[0], day[1] - p[1]]);
                        let len2 = u[0] * u[0] + u[1] * u[1];
                        let t = (u[0] * w[0] + u[1] * w[1]) / len2;
                        e.vertices[from].bulge.is_none() && (u[0] * w[1] - u[1] * w[0]).abs() <= 1e-6 * len2.sqrt().max(1.0) && t > 1e-9 && t < 1.0 - 1e-9
                    })
                };
                let prev = if i > 0 { Some(i - 1) } else if shut { Some(ring - 1) } else { None };
                let next = if i + 1 < ring { Some(i + 1) } else if shut { Some(0) } else { None };
                let on = if lies(next, i) { Some(true) } else if prev.is_some_and(|k| lies(Some(k), k)) { Some(false) } else { None };
                Some(Touch { edge: e.id, node, on })
            };
            [touch(0, d), touch(1, c)]
        };
        let z = d[2];
        // A target of cut and fill slopes (an elevation, a surface) meets
        // the ground where it does: its daylight's points at their own
        // elevations.
        if !closed && count > 2 && !g.target.cut_fill() && given.iter().any(|q| q[2] != z) {
            return Err(invalid("the daylight's points are not at one elevation"));
        }
        let along = |from: [f64; 3], to: [f64; 3], u: [f64; 2]| (to[0] - from[0]) * u[0] + (to[1] - from[1]) * u[1];
        // Along segment j, rising as it does.
        let run = |from: [f64; 3], j: usize, by: f64| {
            let (u, rise) = (dir(j), (pt(j + 1)[2] - pt(j)[2]) / span(pt(j), pt(j + 1)));
            [from[0] + by * u[0], from[1] + by * u[1], from[2] + by * rise]
        };
        let outside_at = |i: usize| (turn(i) > 0.0) != g.left;
        // A closed footprint drawn clockwise has the face inside it on its
        // right; a grading round it goes inward on the side that face is.
        let area: f64 = if closed { (0..segs).map(|j| pt(j)[0] * pt(j + 1)[1] - pt(j + 1)[0] * pt(j)[1]).sum() } else { 1.0 };
        if area == 0.0 {
            return Err(invalid("a closed footprint encloses no area"));
        }
        let ccw = area > 0.0;
        if !ccw {
            (inside, outside) = (outside, inside);
        }
        let inward = closed && g.left == ccw;
        // Each corner takes the daylight's points across from it: the
        // offsets' meeting point on its inside, the arc's two ends on its
        // outside. A closed footprint's start corner takes the first (and,
        // outside, the last) point.
        let mismatch = || invalid("the daylight's points do not match the footprint's corners (one on the inside of each, the arc's two ends on the outside)");
        let sweep_of = |p: [f64; 3], q1: [f64; 3], q2: [f64; 3]| {
            let (r1, r2) = ([q1[0] - p[0], q1[1] - p[1]], [q2[0] - p[0], q2[1] - p[1]]);
            (r1[0] * r2[1] - r1[1] * r2[0]).atan2(r1[0] * r2[0] + r1[1] * r2[1])
        };
        let mut corners = Vec::new();
        let mut graphs = Vec::new();
        let mut next = 1 + usize::from(crossing.is_some());
        let end = if closed && !outside_at(0) { given.len() } else { given.len() - 1 };
        for i in 1..count - usize::from(!closed) {
            let p = pt(i);
            if turn(i).abs() < 1e-9 {
                return Err(invalid("the footprint does not turn at a middle point"));
            }
            if outside_at(i) {
                let (Some(&q1), Some(&q2), true) = (given.get(next), given.get(next + 1), next + 1 < end) else {
                    return Err(mismatch());
                };
                // The arc turns as the daylight's lines either side of it
                // do: about the corner at a distance; at its own reach on
                // either side to a target of cut and fill slopes (measured
                // on a surface: within 0.03% of the stored bulge).
                // ponytail: the application solves that arc against the
                // ground; its exact rule is not found.
                let sweep = match g.target.cut_fill() {
                    true => {
                        let (before, after) = (given[next - 1], given.get(next + 2).copied().unwrap_or(given[0]));
                        let (u, v) = ([q1[0] - before[0], q1[1] - before[1]], [after[0] - q2[0], after[1] - q2[1]]);
                        (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1])
                    }
                    false => sweep_of(p, q1, q2),
                };
                next += 2;
                // On the left of a right turn the arc's edge runs back to
                // the corner, its end marked.
                graphs.push(if g.left {
                    Inner { nodes: vec![q1, p, q2], edges: vec![(0x32, 1, 2, 0xA), (0x82, 3, 2, 0x80_000A)], entries: vec![(1, 0)] }
                } else {
                    Inner { nodes: vec![p, q1, q2], edges: vec![(0x32, 1, 2, 0xA), (0x80_0002, 1, 3, 0xA)], entries: vec![(1, entry_rank(p, q1, q2))] }
                });
                corners.push(Corner::Arc { at: p, q1, q2, sweep });
            } else {
                let Some(&m) = given.get(next).filter(|_| next < end) else {
                    return Err(mismatch());
                };
                let (before, after) = (given[next - 1], given.get(next + 1).copied().unwrap_or(given[0]));
                next += 1;
                if along(before, m, dir(i - 1)) <= 0.0 || along(m, after, dir(i)) <= 0.0 {
                    return Err(invalid("the daylight's offsets cross before a corner (the footprint's segments are too short for the distance)"));
                }
                // From the meeting point on the left, from the corner on
                // the right.
                graphs.push(Inner { nodes: if g.left { vec![m, p] } else { vec![p, m] }, edges: vec![(0x2, 1, 2, 0xA)], entries: vec![(1, 0)] });
                corners.push(Corner::Miter(m));
            }
        }
        if next != end {
            return Err(mismatch());
        }
        // The face's own graph: the corners' one after another. A closed
        // footprint's start corner opens it (after the first corner's on
        // the left of a counter-clockwise ring): outside, its start
        // projection (on the left from the corner, on the right back to
        // it), the end projection closing the graph; inside, its line (on
        // the left from the corner, on the right to it).
        let mut inner = Inner::default();
        let a = pt(0);
        let after_first = g.left && ccw;
        let mut graphs = graphs.into_iter();
        if closed && after_first {
            graphs.next().into_iter().for_each(|x| inner.push(x));
        }
        if closed && outside_at(0) {
            let (q1, q2) = (c, d);
            let a_at = inner.nodes.len() as i32 + if g.left { 1 } else { 2 };
            inner.push(Inner { nodes: if g.left { vec![a, q2] } else { vec![q2, a] }, edges: vec![(0x2, 1, 2, 0xA)], entries: vec![(1, 0)] });
            graphs.for_each(|x| inner.push(x));
            if let Some(last) = inner.edges.last_mut() {
                last.0 |= 0x30;
            }
            inner.nodes.push(q1);
            let q1_at = inner.nodes.len() as i32;
            inner.edges.push(if g.left { (0x82, q1_at, a_at, 0x80_000A) } else { (0x80_0002, a_at, q1_at, 0xA) });
            corners.push(Corner::Arc { at: a, q1, q2, sweep: sweep_of(a, q1, q2) });
        } else if closed {
            let m = d;
            if along(c, m, dir(segs - 1)) <= 0.0 || along(m, given.get(1).copied().unwrap_or(m), dir(0)) <= 0.0 {
                return Err(invalid("the daylight's offsets cross before a corner (the footprint's segments are too short for the distance)"));
            }
            inner.push(Inner { nodes: if g.left { vec![a, m] } else { vec![m, a] }, edges: vec![(0x2, 1, 2, 0xA)], entries: vec![(1, 0)] });
            graphs.for_each(|x| inner.push(x));
            corners.push(Corner::Miter(m));
        } else {
            graphs.for_each(|x| inner.push(x));
        }
        // Each segment's face before the corners trim it ends where its
        // daylight, run on along the segment, is across from the corner
        // (between two inside corners, where its offset line is across from
        // its ends).
        let corner_before = |j: usize| if j > 0 { corners.get(j - 1) } else if closed { corners.last() } else { None };
        let corner_after = |j: usize| corners.get(j).filter(|_| closed || j + 1 < segs);
        let mut quads = Vec::new();
        for j in 0..segs {
            let (p, q, u) = (pt(j), pt(j + 1), dir(j));
            let from = match corner_before(j) {
                None => Some(d),
                Some(Corner::Arc { q2, .. }) => Some(*q2),
                Some(Corner::Miter(_)) => None,
            };
            let to = match corner_after(j) {
                None => Some(c),
                Some(Corner::Arc { q1, .. }) => Some(*q1),
                Some(Corner::Miter(_)) => None,
            };
            let (from, to) = match (from, to, corner_before(j)) {
                (Some(f), Some(t), _) => (f, t),
                (Some(f), None, _) => (f, run(f, j, span(p, q))),
                (None, Some(t), _) => (run(t, j, -span(p, q)), t),
                (None, None, Some(Corner::Miter(m))) => {
                    let f = run(*m, j, along(*m, p, u));
                    (f, run(f, j, span(p, q)))
                }
                (None, None, _) => return Err(mismatch()),
            };
            quads.push([p, q, to, from]);
        }
        let anchor = g.anchor;
        if !anchor.iter().all(|v| v.is_finite()) {
            return Err(invalid("the grading's anchor must be a finite point"));
        }
        // A closed footprint's inside face takes a new id (the first), the
        // grading's face the next.
        let face = self.next_face + i32::from(closed || two_faced);
        let renamed = (closed || two_faced).then_some((inside, self.next_face));
        let mut before = Orders::of(self);
        if let Some((old, new)) = renamed {
            before.faces.iter_mut().filter(|x| x.0 == old).for_each(|x| x.0 = new);
        }
        let graded = Graded {
            keys: [self.next_key, self.next_key + 1],
            group_element: self.next_element,
            face_element: self.next_element + 1,
            daylight: self.next_edge,
            start_edge: if closed { 0 } else { self.next_edge + 1 },
            end_edge: if closed { 0 } else { self.next_edge + 2 },
            face,
            renamed,
            inward,
            footprint: edge,
            word: if g.left { LEFT_WORD } else { RIGHT_WORD },
            quads,
            corners: corners.clone(),
            inner,
            // Where the face starts along the footprint: across from it, or
            // past a closed footprint's inside start corner.
            // (An open one's square across from the daylight's start, as
            // the application projects it: off by the daylight's rounding
            // on a slanted footprint, measured to the last digit; from the
            // footprint's start when its start projection runs aslant.)
            // ponytail: measured on one slanted footprint and one aslant
            // start; the rule between them is not known further.
            start: match cut {
                Some(x) => x.from,
                None if !closed => {
                    let (p, q) = (pt(0), pt(1));
                    let (u, w) = ([q[0] - p[0], q[1] - p[1]], [d[0] - p[0], d[1] - p[1]]);
                    let along = (w[0] * u[0] + w[1] * u[1]) / (u[0] * u[0] + u[1] * u[1]) * u[0].hypot(u[1]) + 0.0;
                    if along.abs() < 1e-6 { along } else { 0.0 }
                }
                None if !outside_at(0) => along(a, d, dir(0)),
                None => 0.0,
            },
            length: length + cut.map_or(0.0, |x| x.from),
            anchor,
            split: crossing.map(|(at, chainage)| Split { at, chainage, key: self.next_key + 2, face_element: self.next_element + 2, face: face + 1 }),
            before,
        };
        let day = given.clone();
        // A range's start and end points first, the daylight's after them.
        let range_start = cut.and_then(|x| x.start).map(|_| self.next_node);
        let range_node = cut.map(|_| self.next_node + i32::from(range_start.is_some()));
        let first_node = self.next_node + i32::from(range_start.is_some()) + i32::from(range_node.is_some());
        let day_ids: Vec<i32> = (0..day.len() as i32).map(|i| first_node + i).collect();
        let (start_node, end_node) = (first_node, *day_ids.last().unwrap());
        // The keys: the footprint's start and end.
        // A crossing's key (form 24) at its point, the end's one on.
        let split_points = usize::from(graded.split.is_some());
        let mut new_keys = Vec::new();
        // Along a range, at its points in the footprint as it is then.
        let key_at = match cut {
            None => [0.0, (segs + split_points) as f64],
            Some(x) => [x.start.map_or(0, |j| j + 1) as f64, (x.end + 1 + usize::from(x.start.is_some())) as f64],
        };
        let ends = graded.keys.iter().zip(key_at).map(|(k, i)| (*k, 22, i));
        for (key, form, index) in ends.chain(graded.split.map(|s| (s.key, 24, 1.0))) {
            let mut o = Vec::new();
            bl(&mut o, key);
            bl(&mut o, form);
            bd(&mut o, index);
            // The flag word: the side at bit 9 (17 bits, measured).
            o.extend("100000000".chars().map(|c| c == '1'));
            o.push(g.left);
            o.extend("0101010".chars().map(|c| c == '1'));
            bl(&mut o, key);
            bl(&mut o, 0);
            bl(&mut o, 0);
            new_keys.push(KeyEntry { key, form, bits: o });
        }
        self.next_key += 2 + split_points as i32;
        insert_hashed(&mut self.keys, new_keys, |k| k.key, true)?;
        // The elements (bits written later; placeholders keep the order).
        let mut new_elements = vec![
            Element { id: graded.group_element, kind: 2, bits: Vec::new() },
            Element { id: graded.face_element, kind: 1, bits: Vec::new() },
        ];
        new_elements.extend(graded.split.map(|s| Element { id: s.face_element, kind: 1, bits: Vec::new() }));
        self.next_element += 2 + split_points as i32;
        insert_hashed(&mut self.elements, new_elements, |e| e.id, true)?;
        // The nodes: the daylight's points.
        let mut new_nodes: Vec<Node> = day.iter().zip(&day_ids).map(|(p, id)| Node { id: *id, x: p[0], y: p[1], z: p[2], next: 0 }).collect();
        if let Some(id) = range_node {
            let p = pt(count - 1);
            new_nodes.insert(0, Node { id, x: p[0], y: p[1], z: p[2], next: 0 });
        }
        if let Some(id) = range_start {
            let p = pt(0);
            new_nodes.insert(0, Node { id, x: p[0], y: p[1], z: p[2], next: 0 });
        }
        self.next_node += new_nodes.len() as i32;
        insert_hashed(&mut self.nodes, new_nodes, |n| n.id, true)?;
        let node_ids: Vec<i32> = self.nodes.iter().map(|n| n.id).collect();
        for (i, n) in self.nodes.iter_mut().enumerate() {
            n.next = node_ids.get(i + 1).copied().unwrap_or(0);
        }
        // The faces either side of the footprint and the daylight: the
        // grading's face between them; behind the footprint and beyond the
        // daylight, the face the footprint lay in (open), or the inside's
        // new face and the outside.
        let f = graded.face;
        let inside_new = renamed.map_or(outside, |x| x.1);
        let behind = if inward || !closed { outside } else { inside_new };
        let beyond = if inward { inside_new } else { outside };
        // Between two faces: the grading in the one on its side, the other
        // behind it (the left one under its new id).
        let rename = |x: i32| if two_faced && x == inside { inside_new } else { x };
        let graded_side = if two_faced && g.left { inside } else { outside };
        let (behind, beyond) = match (two_faced, g.left) {
            (true, true) => (outside, inside_new),
            (true, false) => (inside_new, outside),
            _ => (behind, beyond),
        };
        if two_faced {
            for x in self.edges.iter_mut().flat_map(|e| e.vertices.iter_mut()) {
                (x.left, x.right) = (rename(x.left), rename(x.right));
            }
            if let Some(x) = self.faces.iter_mut().find(|x| x.id == inside) {
                (x.id, x.id2) = (inside_new, inside_new);
            }
        }
        // Across a touched edge from the grading: the face beyond the
        // segment its projection runs along.
        let across = |t: &Touch| -> i32 {
            let e = self.edges.iter().find(|e| e.id == t.edge);
            let seg = e.and_then(|e| {
                let ring = e.vertices.len();
                let i = e.vertices[..ring].iter().position(|x| x.node == t.node)?;
                let x = match t.on {
                    Some(true) => &e.vertices[i],
                    Some(false) => &e.vertices[if i > 0 { i - 1 } else { ring - 1 }],
                    None => return None,
                };
                Some((x.left, x.right))
            });
            seg.map_or(beyond, |(l, r)| if l == rename(graded_side) { r } else { l })
        };
        let across = touched.map(|t| t.map(|t| across(&t)));
        // The face the application traces again from the touched edge (the
        // end's when both touch): the one left of the segment into the
        // touched point (into the daylight's, where the projection runs
        // back along the edge), entered at that segment's start.
        let retraced = touched[usize::from(touches[1])].and_then(|t| {
            let e = self.edges.iter().find(|e| e.id == t.edge)?;
            let shut = e.flags & 1 != 0;
            let ring = e.vertices.len();
            let i = e.vertices[..ring].iter().position(|x| x.node == t.node)?;
            let k = if i > 0 { i - 1 } else if shut { ring - 1 } else { return None };
            let into = if t.on == Some(false) { if touches[1] { end_node_hint } else { start_node_hint } } else { t.node };
            Some((e.vertices[k].node, into, e.vertices[k].left))
        });
        let sides = |into_face_on_left: bool| if into_face_on_left { (f, beyond) } else { (beyond, f) };
        let footprint_sides = if g.left { (f, behind) } else { (behind, f) };
        let daylight_sides = if g.left { (beyond, f) } else { (f, beyond) };
        // The edges: the footprint's sides, keys, group and marks; read
        // edges take the read marks; the new edges.
        for e in &mut self.edges {
            // A feature line drawn this session and not graded: 0x30 on its
            // points but the last, its 0x8 kept (measured; read back, the
            // read marks give both forms alike).
            if e.flags & READ_EDGE == 0 && marks.drawn.contains(&e.id) {
                let last = e.vertices.len().saturating_sub(1);
                for v in &mut e.vertices[..last] {
                    v.flags |= 0x30;
                }
            } else if e.flags & READ_EDGE == 0 && !(session && e.id == edge) {
                // An edge a grading wrote this session stays unread, its 0x8
                // kept; one the file came with takes the read marks
                // (measured: a session's first grading after the file
                // opened).
                let read = !marks.graded.contains(&e.id);
                if read {
                    e.flags |= READ_EDGE;
                }
                if let Some(last) = e.vertices.last_mut() {
                    if read {
                        last.flags &= !8;
                    }
                    // A closed daylight's last point (its arc or line back
                    // to its start) takes 0x10 too.
                    if e.flags & 1 != 0 && (last.flags & !8 == 0x10F_0022 || last.flags & !8 == 0x22) {
                        last.flags |= 0x10;
                    }
                }
                // A grading's end projection takes 0x10 too, as its start
                // projection has (0x32); read with the file, 0x40 as well
                // (0x22 or 0x32 to 0x72).
                if let Some(first) = e.vertices.first_mut() {
                    if read && marks.ends.contains(&e.id) && (first.flags == 0x22 || first.flags == 0x32) {
                        first.flags = 0x72;
                    } else if first.flags == 0x22 {
                        first.flags |= 0x10;
                    } else if first.flags == 0x12 {
                        // One from a range's end (0x12) takes 0x20
                        // (measured: a range graded after another).
                        first.flags = 0x32;
                    }
                }
            }
            if e.id == edge {
                let (l, r) = footprint_sides;
                // Along a range, its points alone take the face.
                let graded_points = cut.map_or(0..real_ring, |x| x.lo..x.end + 1);
                for (i, x) in e.vertices[..real_ring].iter_mut().enumerate() {
                    if graded_points.contains(&i) {
                        x.left = l;
                        x.right = r;
                    }
                    x.flags |= 0x30;
                }
                // An erased grading's marks on the last point go.
                if closed {
                    e.vertices[ring - 1].flags &= !0xC0;
                }
                // Round a clockwise footprint graded outward, its last
                // point takes 0x40 (measured).
                if closed && !inward && !ccw {
                    e.vertices[ring - 1].flags |= 0x40;
                }
                e.lists[0] = graded.keys.to_vec();
                e.lists[1] = vec![graded.group_element];
                // The crossing: a point of the footprint (0x430), the second
                // face beside it on, its key between the ends'.
                if let Some(s) = graded.split {
                    let (l, r) = if g.left { (s.face, behind) } else { (behind, s.face) };
                    e.vertices.insert(1, Vertex { kind: 0, flags: 0x430, node: day_ids[1], left: l, right: r, bulge: None });
                    e.lists[0].insert(1, s.key);
                }
                // A range's ends: points of the footprint, ungraded past
                // the end, graded on from the start.
                if let (Some(node), Some(x)) = (range_node, cut) {
                    e.vertices.insert(x.end + 1, Vertex { kind: 0, flags: 0x430, node, left: outside, right: outside, bulge: None });
                    if let (Some(node), Some(j)) = (range_start, x.start) {
                        e.vertices.insert(j + 1, Vertex { kind: 0, flags: 0x430, node, left: l, right: r, bulge: None });
                    }
                }
            }
        }
        // The touched edges: the daylight's point a new point of one where
        // the projection runs along it, the segment the two share beside the
        // grading's face; that segment's first point (in the edge's order)
        // takes 0x2000, its second 0x40 (the touched point alone 0x40 where
        // the projection leaves the edge).
        let graded_now = rename(graded_side);
        for (t, id) in touched.iter().zip([start_node, end_node]) {
            let Some(t) = t else { continue };
            let e = self.edges.iter_mut().find(|e| e.id == t.edge).ok_or_else(|| invalid("a touched edge is missing"))?;
            let ring = e.vertices.len();
            let i = e.vertices[..ring].iter().position(|x| x.node == t.node).ok_or_else(|| invalid("a touched edge lost the footprint's point"))?;
            let beside = |x: &mut Vertex| {
                if x.left == graded_now {
                    x.left = f;
                } else if x.right == graded_now {
                    x.right = f;
                }
            };
            match t.on {
                None => e.vertices[i].flags |= 0x40,
                Some(true) => {
                    let y = Vertex { kind: 0, flags: 0xC70, node: id, left: e.vertices[i].left, right: e.vertices[i].right, bulge: None };
                    beside(&mut e.vertices[i]);
                    e.vertices[i].flags |= 0x2000;
                    e.vertices.insert(i + 1, y);
                }
                Some(false) => {
                    let k = if i > 0 { i - 1 } else { ring - 1 };
                    let mut x = Vertex { kind: 0, flags: 0x2C30, node: id, left: e.vertices[k].left, right: e.vertices[k].right, bulge: None };
                    beside(&mut x);
                    e.vertices[i].flags |= 0x40;
                    e.vertices.insert(if i > 0 { i } else { ring }, x);
                }
            }
        }
        let new_edge = |id: i32, points: Vec<(i32, i32, i32, Option<f64>)>, (l, r): (i32, i32)| {
            let last = points.len() - 1;
            Edge {
                id,
                flags: FEATURE_LINE_EDGE | i32::from(closed),
                vertices: points.into_iter().enumerate().map(|(i, (kind, flags, node, bulge))| if i == last && !closed { Vertex { kind, flags, node, left: 0, right: 0, bulge } } else { Vertex { kind, flags, node, left: l, right: r, bulge } }).collect(),
                lists: [Vec::new(), Vec::new(), vec![graded.face_element], Vec::new()],
            }
        };
        // Which new edge closes the face: the daylight when both its ends
        // lie on touched edges, the start projection when the daylight's
        // end does (the footprint's end on it), else the end projection; a
        // projection along a touched edge never (measured). The closing
        // edge is marked on the side of the face traced again: 0x10 with it
        // on its left, else 0x20.
        let d_on = touched[0].is_some_and(|t| t.on.is_some());
        let c_on = touched[1].is_some_and(|t| t.on.is_some());
        let closing = if d_on && c_on { Closing::Daylight } else if c_on { Closing::Start } else { Closing::End };
        let close_mark = |(l, _): (i32, i32)| if retraced.is_some_and(|x| x.2 == l) { 0x12 } else { 0x22 };
        let on_edge = |(l, r): (i32, i32), a: Option<i32>| a.map_or((l, r), |a| (if l == beyond { a } else { l }, if r == beyond { a } else { r }));
        let day_first = match closing {
            Closing::Daylight if touching => close_mark(daylight_sides),
            _ if d_on => 0x32,
            _ => 0xB2,
        };
        let mut daylight = vec![(0, day_first, start_node, None)];
        // Through the crossing, the footprint's point.
        daylight.extend(graded.split.map(|_| (0, 0x32, day_ids[1], None)));
        let mut ids_on = day_ids[1..].iter().copied();
        for corner in &corners[..count - 2 + usize::from(closed)] {
            let id = ids_on.next().unwrap_or(0);
            match corner {
                Corner::Miter(_) => daylight.push((0, 0x32, id, None)),
                Corner::Arc { sweep, .. } => {
                    daylight.push((1, 0x10F_0032, id, Some((sweep / 4.0).tan())));
                    daylight.push((0, 0x32, ids_on.next().unwrap_or(0), None));
                }
            }
        }
        // A closed daylight's last point: the arc back to its start, or the
        // line, both without 0x10; graded inward, the inside's side marked
        // (0x80 on the left, 0x40 on the right).
        let inner_mark = if !inward { 0 } else if g.left { 0x80 } else { 0x40 };
        match corners.last().filter(|_| closed) {
            Some(Corner::Arc { sweep, .. }) => daylight.push((1, 0x10F_0022 | inner_mark, end_node, Some((sweep / 4.0).tan()))),
            Some(Corner::Miter(_)) => {
                if let Some(last) = daylight.last_mut().filter(|x| x.0 == 0) {
                    last.1 = 0x22 | inner_mark;
                }
            }
            None => daylight.push((2, 0xA, end_node, None)),
        }
        let (a_node, b_node) = match cut {
            None => (ids[0], ids[count - 1]),
            Some(x) => (range_start.unwrap_or(ids[0]), range_node.unwrap_or(ids[x.end])),
        };
        let mut new_edges = vec![new_edge(graded.daylight, daylight, daylight_sides)];
        if !closed {
            // A projection along a touched edge: 0x1002, the face across
            // the edge on the touched side.
            let start_sides = if d_on { on_edge(sides(!g.left), across[0]) } else { sides(!g.left) };
            let start_flags = if d_on { 0x1002 } else if touching && matches!(closing, Closing::Start) { close_mark(start_sides) } else { 0x32 };
            new_edges.push(new_edge(graded.start_edge, vec![(0, start_flags, a_node, None), (2, 0xA, start_node, None)], start_sides));
            // From a range's end, the range from a point: 0x12 (measured
            // round a corner; 0x22 from the footprint's start).
            // ponytail: which of the two (the start point, the corner) gives
            // 0x12 is not told apart yet.
            let end_flags = if range_start.is_some() { 0x12 } else { 0x22 };
            let end_sides = if c_on { on_edge(sides(g.left), across[1]) } else { sides(g.left) };
            let end_flags = if c_on { 0x1002 } else if touching && matches!(closing, Closing::End) { close_mark(end_sides) } else { end_flags };
            new_edges.push(new_edge(graded.end_edge, vec![(0, end_flags, b_node, None), (2, 0xA, end_node, None)], end_sides));
        }
        // Past the crossing the daylight and the end projection bound the
        // second face.
        if let Some(s) = graded.split {
            (new_edges[0].vertices[1].left, new_edges[0].vertices[1].right) = if g.left { (beyond, s.face) } else { (s.face, beyond) };
            new_edges[0].lists[2].push(s.face_element);
            (new_edges[2].vertices[0].left, new_edges[2].vertices[0].right) = if g.left { (s.face, outside) } else { (outside, s.face) };
            new_edges[2].lists[2] = vec![s.face_element];
        }
        self.next_edge += new_edges.len() as i32;
        insert_hashed(&mut self.edges, new_edges, |e| e.id, true)?;
        // The faces. A loop enters a node by the edge whose rank (by
        // direction, counter-clockwise from east) it gives, the face on that
        // edge's right. Open: the new face enters at the footprint's end
        // (right) or the daylight's (left) by the end projection; the
        // island's entry at the footprint's start leaves, and the island
        // enters last at the daylight's end (right) or the footprint's start
        // (left).
        let island = self.faces.iter().position(|x| x.id == outside).ok_or_else(|| invalid("the footprint's face is missing"))?;
        // A range from a point of the footprint leaves the island as it is.
        let island_kept = cut.is_some_and(|x| x.start.is_some());
        if !island_kept && !touching {
            let entry_at = self.faces[island].loops.iter().position(|l| *l == (a_node, 0) || closed && l.0 == a_node).ok_or_else(|| invalid("the footprint's face does not enter at its start (the stages' island form)"))?;
            self.faces[island].loops.remove(entry_at);
        }
        let mut new_faces = Vec::new();
        if closed {
            // Along the footprint and the daylight from their starts, and
            // back: the daylight runs back from its start by its arc (its
            // line from the start), and from its end back to its start.
            // Each loop enters a node by the edge leaving it with the face
            // on its right: forward along the footprint or the daylight when
            // the face is on their right, back when on their left.
            let back_of_day = if outside_at(0) { [d[0] - dir(0)[0], d[1] - dir(0)[1], z] } else { c };
            let on_to_start = if outside_at(0) { [c[0] + dir(segs - 1)[0], c[1] + dir(segs - 1)[1], z] } else { d };
            let back_of_end = if day.len() > 1 { day[day.len() - 2] } else { d };
            let enter = |face: i32, (_, r): (i32, i32), id: i32, at: [f64; 3], on: [f64; 3], back: [f64; 3]| (id, if face == r { entry_rank(at, on, back) } else { entry_rank(at, back, on) });
            let at_a = |face: i32| enter(face, footprint_sides, a_node, a, pt(1), pt(segs - 1));
            let at_b = |face: i32| enter(face, footprint_sides, b_node, pt(segs - 1), a, pt(segs - 2));
            let at_d = |face: i32| enter(face, daylight_sides, start_node, d, day[1], back_of_day);
            let at_c = |face: i32| enter(face, daylight_sides, end_node, c, on_to_start, back_of_end);
            let old = self.faces.iter().position(|x| x.id == inside).ok_or_else(|| invalid("the footprint's inside face is missing"))?;
            let old = self.faces.remove(old);
            // Where each face's loop enters (measured): the inside's new
            // face, the grading's face, the island.
            let (inner_loops, grading_loops, island_entry) = match (inward, ccw) {
                (true, true) => (vec![at_d(inside_new)], vec![at_a(f), at_c(f)], at_a(outside)),
                (true, false) => (vec![at_c(inside_new)], vec![at_b(f), at_d(f)], at_a(outside)),
                (false, true) => (old.loops.clone(), vec![at_d(f), at_a(f)], at_d(outside)),
                (false, false) => (old.loops.clone(), vec![at_c(f), at_a(f)], at_d(outside)),
            };
            let island = self.faces.iter_mut().find(|x| x.id == outside).ok_or_else(|| invalid("the footprint's face is missing"))?;
            island.loops.push(island_entry);
            // An inside an erased grading left (0x6) is marked again.
            new_faces.push(Face { id: inside_new, id2: inside_new, flags: old.flags | 0x8, loops: inner_loops });
            new_faces.push(Face { id: f, id2: f, flags: 0xE, loops: grading_loops });
            self.next_face += 2;
        } else {
            let (c_end, b_end) = (day[day.len() - 1], pt(count - 1));
            // A range's end has the footprint on beyond it too.
            let on = cut.map_or(0, |x| entry_rank(b_end, c_end, x.beyond));
            let entry = if g.left { (end_node, entry_rank(c_end, b_end, day[day.len() - 2])) } else { (b_node, entry_rank(b_end, c_end, pt(count - 2)) + on) };
            // The island leaves the footprint's start along the footprint
            // (left), the daylight's end along the end projection (right).
            if !island_kept && !touching {
                self.faces[island].loops.push(if g.left { (a_node, entry_rank(a, pt(1), day[0])) } else { (end_node, entry_rank(c_end, b_end, day[day.len() - 2])) });
            }
            // Ending on touched edges: the new face enters by its closing
            // edge (with the face on its right); the face traced again by
            // the edge after the touched segment; a renamed face beyond the
            // daylight by the closing edge's other side; the rest as they
            // were (measured).
            let entry = match touching {
                false => entry,
                true => {
                    let (from, to) = match (closing, g.left) {
                        (Closing::End, true) => (end_node, b_node),
                        (Closing::End, false) => (b_node, end_node),
                        (Closing::Start, true) => (a_node, start_node),
                        (Closing::Start, false) => (start_node, a_node),
                        (Closing::Daylight, true) => (start_node, day_ids[1]),
                        (Closing::Daylight, false) => (end_node, day_ids[day_ids.len() - 2]),
                    };
                    let rank = |a: i32, b: i32| self.leaving(a, b).ok_or_else(|| invalid("a touched footprint's face entry does not read"));
                    let entry = rank(from, to)?;
                    let (p, z, again) = retraced.ok_or_else(|| invalid("the touched edge's segment into the footprint does not read"))?;
                    if again != beyond && again != behind {
                        return Err(invalid("the touched edge's face beside the footprint is not the footprint's (measured inside a pad)"));
                    }
                    let next = self.turn_after(p, z).ok_or_else(|| invalid("the face beside a touched edge has no entry after the touched segment"))?;
                    let other = if two_faced && beyond == inside_new && beyond != again { Some(rank(to, from)?) } else { None };
                    for x in &mut self.faces {
                        let loops = if x.id == again { Some(next) } else if x.id == beyond { other } else { None };
                        if let Some(l) = loops {
                            if x.loops.len() != 1 {
                                return Err(invalid("a face beside a touched footprint has islands (not measured)"));
                            }
                            x.loops = vec![l];
                        }
                    }
                    entry
                }
            };
            match graded.split {
                None => new_faces.push(Face { id: f, id2: f, flags: 0xE, loops: vec![entry] }),
                // The first face enters the footprint's start by the start
                // projection, the second where a whole face would.
                Some(s) => {
                    new_faces.push(Face { id: f, id2: f, flags: 0xE, loops: vec![(a_node, entry_rank(a, day[0], pt(1)))] });
                    new_faces.push(Face { id: s.face, id2: s.face, flags: 0xE, loops: vec![entry] });
                }
            }
            self.next_face += 1 + split_points as i32 + i32::from(two_faced);
        }
        insert_hashed(&mut self.faces, new_faces, |x| x.id, true)?;
        Ok(graded)
    }

    /// The directions (counter-clockwise from east) of the edges leaving
    /// node `at`, with the node each leads to.
    fn around(&self, at: i32) -> Vec<(f64, i32)> {
        let point = |id: i32| self.nodes.iter().find(|n| n.id == id).map(|n| [n.x, n.y]);
        let Some(p) = point(at) else { return Vec::new() };
        let mut out = Vec::new();
        for e in &self.edges {
            let shut = e.flags & 1 != 0;
            let ring = e.vertices.len();
            for k in (0..ring).filter(|k| e.vertices[*k].node == at) {
                let prev = if k > 0 { Some(k - 1) } else if shut { Some(ring - 1) } else { None };
                let next = if k + 1 < ring { Some(k + 1) } else if shut { Some(0) } else { None };
                for j in [prev, next].into_iter().flatten() {
                    let to = e.vertices[j].node;
                    if let Some(q) = point(to) {
                        out.push(((q[1] - p[1]).atan2(q[0] - p[0]).rem_euclid(std::f64::consts::TAU), to));
                    }
                }
            }
        }
        out
    }

    /// The loop entry leaving `at` toward `to`: the edge's rank among the
    /// node's by direction (see [`entry_rank`]).
    fn leaving(&self, at: i32, to: i32) -> Option<(i32, i32)> {
        let all = self.around(at);
        let a = all.iter().find(|x| x.1 == to)?.0;
        Some((at, all.iter().filter(|x| x.0 < a - 1e-9).count() as i32))
    }

    /// The loop entry leaving `at` by the edge next counter-clockwise from
    /// the one toward `from` (a loop coming in from `from`, its face on
    /// its right).
    fn turn_after(&self, at: i32, from: i32) -> Option<(i32, i32)> {
        let all = self.around(at);
        let a0 = all.iter().find(|x| x.1 == from)?.0;
        let next = all.iter().filter(|x| (x.0 - a0).rem_euclid(std::f64::consts::TAU) > 1e-9).min_by(|p, q| (p.0 - a0).rem_euclid(std::f64::consts::TAU).total_cmp(&(q.0 - a0).rem_euclid(std::f64::consts::TAU)))?;
        self.leaving(at, next.1)
    }

    /// A grading face's last head word: 1, with 8 for a target of cut and
    /// fill slopes the footprint stands above somewhere: a daylight point
    /// below the footprint point nearest it (measured on elevations and
    /// surfaces, down, up and across; a one-slope target keeps 1 either
    /// way).
    fn face_word(&self, footprint: i32, g: &GradeToDistance, daylight: &[[f64; 3]]) -> i32 {
        let foot: Vec<&Node> = self
            .edges
            .iter()
            .find(|e| e.id == footprint)
            .map(|e| e.vertices.iter().filter_map(|v| self.nodes.iter().find(|x| x.id == v.node)).collect())
            .unwrap_or_default();
        let below = |d: &[f64; 3]| {
            foot.iter()
                .min_by(|p, q| (p.x - d[0]).hypot(p.y - d[1]).total_cmp(&(q.x - d[0]).hypot(q.y - d[1])))
                .is_some_and(|p| d[2] < p.z - 1e-9)
        };
        if g.target.cut_fill() && daylight.iter().any(below) { 9 } else { 1 }
    }

    /// The container's bits with the new elements written.
    fn write(&mut self, n: &Graded, g: &GradeToDistance) -> Vec<bool> {
        let [k0, k1] = n.keys;
        let footprint = n.footprint;
        // The footprint edge stands in the group's and face's fourth word.
        let mut group = Vec::new();
        head(&mut group, n.group_element, 2, n.word, [k0, k1, 0, footprint, 0, 0, n.face_element]);
        let mut faces = Vec::new();
        for part in n.face_parts(&g.daylight) {
            let mut face = Vec::new();
            head(&mut face, part.element, 1, n.word, [part.keys[0], part.keys[1], n.daylight, footprint, part.ends[0], part.ends[1], self.face_word(footprint, g, &part.daylight)]);
            face.extend([false, false]);
            bs(&mut face, 2);
            for byte in face_solid(n, g, &part.quads) {
                for i in (0..8).rev() {
                    face.push(byte >> i & 1 == 1);
                }
            }
            face.extend(n.tail_of(&mut Vec::new(), 0, part.around, part.range));
            faces.push((part.element, face));
        }
        for e in &mut self.elements {
            if e.id == n.group_element {
                e.bits = group.clone();
            } else if let Some((_, face)) = faces.iter().find(|x| x.0 == e.id) {
                e.bits = face.clone();
            }
        }
        self.emit()
    }

    /// The container's references with the grading's: see the module.
    #[expect(clippy::too_many_arguments, reason = "one argument per record the references name")]
    fn place_refs(&self, doc: &CadDocument, refs: Vec<Ref>, n: &Graded, container: Handle, copy: Handle, g: &GradeToDistance, lines: &[Handle], grading: Handle) -> Result<Vec<Ref>, DxfError> {
        let soft = |h: u64| Ref(DwgReferenceType::SoftPointer, h);
        let hard = |h: u64| Ref(DwgReferenceType::HardPointer, h);
        let split_key = n.split.map_or(0, |s| s.key);
        let split_element = n.split.map_or(0, |s| s.face_element);
        let split_face = n.split.map_or(0, |s| s.face);
        let is_new_key = |k: i32| n.keys.contains(&k) || k == split_key && k != 0;
        let is_new_element = |e: i32| e == n.group_element || e == n.face_element || e == split_element && e != 0;
        // The old entries' references in the lists' new order (a renamed
        // face's with it).
        let new_edges = n.new_edges();
        let now = Orders::of(self).without(&[n.keys[0], n.keys[1], split_key], &[n.group_element, n.face_element, split_element], &new_edges, &[n.face, split_face]);
        let refs = move_refs(&refs, &n.before, &now).ok_or_else(|| invalid("the container's references do not follow its lists"))?;
        // The old lists' reference counts.
        let mut key_refs = 0;
        for k in self.keys.iter().filter(|k| !is_new_key(k.key)) {
            key_refs += self::key_refs(k.form).ok_or_else(|| invalid("the container keeps an elevation key form whose references are not measured"))?;
        }
        let old_edges = self.edges.len() - new_edges.len();
        let old_faces = self.faces.len() - 1 - usize::from(n.split.is_some());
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
            .filter(|&i| is(refs[i].1, "AECC_GRADING_STYLE") && (refs[i + 1].1 == 0 || is(refs[i + 1].1, "AECC_GRADING_STYLE")) && is(refs[i + 2].1, "AECC_GRADING_GROUP") && (refs[i + 3].1 == 0 || grading_entity(refs[i + 3].1)))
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
            if k.key == split_key {
                inserts.push((at, i, vec![hard(0)]));
            } else if is_new_key(k.key) {
                inserts.push((at, i, vec![hard(0), hard(copy.value())]));
            } else {
                at += self::key_refs(k.form).unwrap_or(1);
            }
        }
        let group_at = place(n.group_element, &[])?;
        let face_at = place(n.face_element, &[(n.group_element, group_at)])?;
        let gi = order.iter().position(|x| *x == n.group_element).unwrap();
        inserts.push((group_at, 1000 + gi, vec![soft(0), soft(container.value()), hard(g.style.value()), hard(g.fill_style.value()), hard(g.group.value()), hard(grading.value())]));
        // Each face's last two: as its start and end projections (none
        // round a closed footprint, one either side of a crossing).
        let mut placed = vec![(n.group_element, group_at)];
        for part in n.face_parts(&g.daylight) {
            let at = if part.element == n.face_element { face_at } else { place(part.element, &placed)? };
            placed.push((part.element, at));
            let end = |e: i32| soft(if e == 0 { 0 } else { container.value() });
            let mut face_refs = vec![soft(container.value()), soft(container.value()), end(part.ends[0]), end(part.ends[1])];
            face_refs.extend(vec![soft(0); n.inner.refs()]);
            let i = order.iter().position(|x| *x == part.element).unwrap();
            inserts.push((at, 1000 + i, face_refs));
        }
        // Edges and graph faces: two each, in list order.
        let mut at = elements_end;
        for (i, e) in self.edges.iter().enumerate() {
            let line = new_edges.iter().position(|x| *x == e.id);
            match line {
                Some(k) => inserts.push((at, 2000 + i, vec![soft(lines[k].value()), soft(0)])),
                None => at += 2,
            }
        }
        for (i, f) in self.faces.iter().enumerate() {
            if f.id == n.face || f.id == split_face && f.id != 0 {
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
fn face_solid(n: &Graded, g: &GradeToDistance, quads: &[[P3; 4]]) -> Vec<u8> {
    let mut s = Solid(vec![AsmClass::AsmHeader { version: "231.0.0.65535".into() }, AsmClass::Body { head: -1, first_lump: 2, tail: [-1, -1] }]);
    // From the last segment back to the first, each outside corner's
    // cone after the segment it leads into; an inside corner trims the
    // segments either side of it to the offsets' meeting point.
    // A closed footprint's start corner (its last) stands before them
    // all, its cone first.
    enum Part {
        Quad(usize, [Option<P3>; 2]),
        Cone(P3, P3, P3, f64),
    }
    let segs = quads.len();
    let closed = n.corners.len() == segs;
    let miter = |c: Option<&Corner>| if let Some(Corner::Miter(m)) = c { Some(*m) } else { None };
    let mut parts = Vec::new();
    if let Some(Corner::Arc { at, q1, q2, sweep }) = n.corners.last().filter(|_| closed) {
        parts.push(Part::Cone(*at, *q1, *q2, *sweep));
    }
    for j in (0..segs).rev() {
        let before = if j > 0 { n.corners.get(j - 1) } else if closed { n.corners.last() } else { None };
        parts.push(Part::Quad(j, [miter(before), miter(n.corners.get(j).filter(|_| closed || j + 1 < segs))]));
        if let Some(Corner::Arc { at, q1, q2, sweep }) = before.filter(|_| j > 0) {
            parts.push(Part::Cone(*at, *q1, *q2, *sweep));
        }
    }
    let lumps: Vec<i32> = parts.iter().map(|_| s.reserve()).collect();
    if let AsmClass::Body { first_lump, .. } = &mut s.0[1] {
        *first_lump = lumps[0];
    }
    for (i, part) in parts.into_iter().enumerate() {
        let next = lumps.get(i + 1).copied().unwrap_or(-1);
        match part {
            Part::Quad(j, trim) => s.quad(lumps[i], next, quads[j], trim),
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
/// A graph face's ring as `face_ring` builds it: its points and its segments.
type FaceRing = (Vec<P3>, Vec<[P3; 2]>);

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
    /// offset); with `trim`, the corners' lines at its start and end, to
    /// the offsets' meeting points.
    fn quad(&mut self, lump: i32, next_lump: i32, q: [P3; 4], trim: [Option<P3>; 2]) {
        let [a, b, c, d] = q;
        // A face either side of a crossing: its footprint's end at its
        // daylight's (the first), or its start (the second).
        if b == c {
            return self.triangle(lump, next_lump, [a, b, d]);
        }
        if a == d {
            return self.triangle(lump, next_lump, [a, b, c]);
        }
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
        // from the footprint, or from a corner's line (the start's first).
        let order: [usize; 4] = match trim {
            [None, None] => [0, 1, 2, 3],
            [None, Some(_)] => [1, 2, 3, 0],
            [Some(_), _] => [3, 0, 1, 2],
        };
        let edges = [ef, ee, ed, es];
        let mut senses = [false, false, true, true];
        if trim[1].is_some() {
            senses[1] = true;
        }
        let co = self.ring(lp, &order.map(|i| edges[i]), &order.map(|i| senses[i]));
        let coedge = |e: usize| co[order.iter().position(|i| *i == e).unwrap()];
        self.edge(ef, va, 0.0, vb, 1.0, coedge(0), line(a, sub(b, a)));
        // The daylight between its ends, or the meeting points.
        let [from, to] = [trim[0].unwrap_or(d), trim[1].unwrap_or(c)];
        self.edge(ed, vd, dist(d, from) / dist(d, c), vc, dist(d, to) / dist(d, c), coedge(2), line(d, sub(c, d)));
        match trim[1] {
            // ponytail: the corner's line rooted at the corner; the
            // stages root it elsewhere on the line (rule not found).
            Some(m) => {
                self.edge(ee, vc, -dist(b, m), vb, 0.0, coedge(1), ray(b, sub(b, m)));
                self.vertex(vc, ee, false, m);
            }
            None => {
                self.edge(ee, vb, 0.0, vc, 1.0, coedge(1), line(b, sub(c, b)));
                self.vertex(vc, ed, true, c);
            }
        }
        match trim[0] {
            Some(m) => self.edge(es, va, 0.0, vd, dist(a, m), coedge(3), ray(a, sub(m, a))),
            None => self.edge(es, va, 0.0, vd, 1.0, coedge(3), line(a, sub(d, a))),
        }
        self.vertex(vd, ed, false, from);
        self.vertex(va, ef, false, a);
        self.vertex(vb, ef, true, b);
    }

    /// A triangular face's lump, round its points in order.
    fn triangle(&mut self, lump: i32, next_lump: i32, p: [P3; 3]) {
        let cross = |p: P3, q: P3| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
        let normal = unit(cross(unit(sub(p[0], p[1])), unit(sub(p[1], p[2]))));
        let u = unit([normal[2], 0.0, -normal[0]]);
        let origin = [0, 1, 2].map(|i| (p[0][i] + p[1][i] + p[2][i]) / 3.0);
        let lp = self.lump(lump, next_lump, AsmClass::PlaneSurface { head: -1, origin, normal, u_direction: u, unknown: [false; 5] }, false);
        let edges = [self.reserve(), self.reserve(), self.reserve()];
        let vertices = [self.reserve(), self.reserve(), self.reserve()];
        let co = self.ring(lp, &edges, &[false; 3]);
        for i in 0..3 {
            let (from, to) = (p[i], p[(i + 1) % 3]);
            self.edge(edges[i], vertices[i], 0.0, vertices[(i + 1) % 3], 1.0, co[i], AsmClass::StraightCurve { head: -1, origin: from, direction: sub(to, from), parameter_range: Some((0.0, 1.0)) });
            self.vertex(vertices[i], edges[i], false, from);
        }
    }

    /// An outside corner's cone lump: about the corner `at`, the daylight's
    /// arc from `q1` to `q2` sweeping `sweep` counter-clockwise.
    #[expect(clippy::too_many_arguments, reason = "the lump ids and the corner geometry of the cone lump it writes")]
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

// ---------------------------------------------------------------------------
// Infills
// ---------------------------------------------------------------------------

/// An infill: a graph face of a group's site filled, at its nodes'
/// elevations, under one style (see [`add_grading_infill`]).
#[derive(Debug, Clone, PartialEq)]
pub struct GradeInfill {
    /// The grading group (`AECC_GRADING_GROUP`).
    pub group: Handle,
    /// The grading style (`AECC_GRADING_STYLE`).
    pub style: Handle,
    /// A point in the face, in plan.
    pub pick: [f64; 2],
    /// The time and writer the face's solid records (as
    /// [`GradeToDistance`]'s).
    pub now: f64,
    pub utc_offset: i32,
    pub product: String,
}

/// Fills the graph face of `g.group`'s site round `g.pick`: the face's
/// grading (the record a face of a site keeps, its graph face's second
/// reference) becomes the group's infill. Measured (an infill of a pad's
/// inside face whose edge a feature line runs into):
///
/// - The container: a group element (kind 2, word 0x300, its seventh word
///   the face element) and a face element (kind 1, word 0x300, last
///   word 1) whose solid is the face cut in triangles between its nodes (a line
///   into the face among them), its tail the group element's; no keys,
///   nodes, edges or graph faces change.
/// - The references: the group's block (two nulls, the style, a null, the
///   group, the grading) and four nulls the face element's; the graph
///   face goes on naming the grading.
/// - The grading keeps its anchor and its face's section; its run names
///   the group element (2, element, element); the group lists it last.
///
/// The face's triangles are its plan's Delaunay cut with its edges kept
/// (the application's on i1 and five variants of the feature line inside
/// a pad: across the pad, into it from an edge or a corner, along it, and
/// lying loose inside it).
///
/// Refused, nothing changed: a face with an arc, already graded or filled,
/// or that keeps no grading of its own.
pub fn add_grading_infill(doc: &mut CadDocument, g: &GradeInfill) -> Result<Handle, DxfError> {
    if object(doc, g.style).is_none_or(|o| o.dxf_name != "AECC_GRADING_STYLE") {
        return Err(invalid("the style is not a grading style"));
    }
    let (container, c, mut s) = group_container(doc, g.group)?;
    let site = c.owner;
    let refs = refs_of(&c).ok_or_else(|| invalid("the container's references do not read"))?;
    // The group's tessellation spacing cuts the face's arcs (measured: also
    // the one a group without a surface keeps).
    // ponytail: a group keeping none takes 10, the application's default.
    let spacing = match object(doc, g.group).and_then(|o| o.grading_group()) {
        Some(crate::classes::aec::civil::GradingGroupRecord::Group(r)) => r.settings.map(|x| x.spacing).filter(|x| *x > 0.0).unwrap_or(10.0),
        _ => 10.0,
    };
    // The face round the pick: the smallest ring holding it.
    let mut best: Option<(f64, usize, FaceRing)> = None;
    for (k, f) in s.faces.iter().enumerate().skip(1) {
        let Some(ring) = face_ring(&s, f.id, spacing) else { continue };
        let area = ring_area(&ring.0);
        if area > 0.0 && in_ring(&ring.0, g.pick) && best.as_ref().is_none_or(|b| area < b.0) {
            best = Some((area, k, ring));
        }
    }
    let (_, k, (ring, segments)) = best.ok_or_else(|| invalid("no face holds the point"))?;
    let face = s.faces[k].id;
    let mut triangles = ear_clip(&ring).ok_or_else(|| invalid("the face does not cut in triangles"))?;
    delaunay_flips(&mut triangles, &segments);
    let slot = refs.len().checked_sub(2 * (s.faces.len() - k) - 1).ok_or_else(|| invalid("the container's references are fewer than its lists take"))?;
    let grading = match Handle::new(refs[slot].1) {
        Handle::NULL => lone_holder(doc, site, &refs).ok_or_else(|| invalid("the face keeps no grading"))?,
        h => h,
    };
    if super::grading_entity::grading_faces(doc, grading).as_deref() != Some(&[face as i16][..]) {
        return Err(invalid("the face's grading is not the face's own"));
    }
    if super::site::site_gradings(doc, container).iter().any(|x| x.grading == grading) {
        return Err(invalid("the face is graded or filled already"));
    }
    let anchor = super::grading_entity::grading_anchor(doc, grading).ok_or_else(|| invalid("the face's grading keeps no anchor"))?;
    // The elements and their references.
    let before = Orders::of(&s);
    let (ge, fe) = (s.next_element, s.next_element + 1);
    s.next_element += 2;
    let mut group_bits = Vec::new();
    head(&mut group_bits, ge, 2, 0x300, [0, 0, 0, 0, 4, 0, fe]);
    let mut face_bits = Vec::new();
    head(&mut face_bits, fe, 1, 0x300, [0, 0, 0, 0, 0, 0, 1]);
    face_bits.extend([false, false]);
    bs(&mut face_bits, 2);
    for byte in infill_solid(&triangles, g) {
        for i in (0..8).rev() {
            face_bits.push(byte >> i & 1 == 1);
        }
    }
    // The element's own graph, empty (the gate's first two bits are the
    // stream's end word's last, see `Inner::bits_with`), then the group
    // element.
    let mut tail = Vec::new();
    bl(&mut tail, GATE);
    face_bits.extend(&tail[2..]);
    for v in [1, 0, 0, 1, 0, 2, 0, 0, ge, 0, 0] {
        bl(&mut face_bits, v);
    }
    bd(&mut face_bits, 0.0);
    bd(&mut face_bits, 0.0);
    insert_hashed(&mut s.elements, vec![Element { id: ge, kind: 2, bits: group_bits }, Element { id: fe, kind: 1, bits: face_bits }], |e| e.id, true)?;
    let soft = |h: u64| Ref(DwgReferenceType::SoftPointer, h);
    let hard = |h: u64| Ref(DwgReferenceType::HardPointer, h);
    let mut refs = with_element_refs(&refs, &before, &s, &[(ge, vec![soft(0), soft(0), hard(g.style.value()), hard(0), hard(g.group.value()), hard(grading.value())]), (fe, vec![soft(0); 4])])?;
    let slot = refs.len() - 2 * (s.faces.len() - k) + 1;
    refs[slot] = soft(grading.value());
    // The grading: the face's section, the run the group element's.
    let (parcel, label_style) = grading_refs(doc, grading)?;
    let Some(EntityType::Extended(x)) = doc.get_entity(grading) else { return Err(invalid("the face's grading is missing")) };
    let common = x.common.clone();
    let trailing = !matches!(&x.data, ExtendedEntityData::Civil(a) if a.typed_handles().len() == 5);
    let skeleton = GradingSkeleton { section_counters: vec![face as i16], run: [2, ge as i16, ge as i16], ..face_skeleton() };
    let bits = s.emit();
    let strings = c.decode().strings;
    write_grading_refs(doc, common, parcel, label_style, &skeleton, anchor, trailing)?;
    add_group_member(doc, g.group, grading)?;
    rewrite_object(doc, container, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    let back = super::site::site_gradings(doc, container);
    if !back.iter().any(|x| x.grading == grading && x.cut_style == g.style && x.daylight_edge == 0 && x.footprint_edge == 0) {
        return Err(invalid("the container does not read back with the infill"));
    }
    Ok(grading)
}

/// Takes back infill `grading` (see [`add_grading_infill`]): its elements
/// and their references leave the container and the group lets it go; it
/// stays its face's grading. Refused, nothing changed, for any other
/// grading.
pub fn remove_grading_infill(doc: &mut CadDocument, grading: Handle) -> Result<(), DxfError> {
    let group = infill_group(doc, grading).ok_or_else(|| invalid("the grading is not an infill"))?;
    let (container, c, mut s) = group_container(doc, group)?;
    let refs = refs_of(&c).ok_or_else(|| invalid("the container's references do not read"))?;
    let before = Orders::of(&s);
    let blocks = element_slices(&refs, &before).ok_or_else(|| invalid("the container's element references do not follow its list"))?;
    let ge = blocks.iter().find(|(id, r)| r.len() == 6 && r[5].1 == grading.value() && s.elements.iter().any(|e| e.id == *id && e.kind == 2)).map(|x| x.0).ok_or_else(|| invalid("the container holds no group element of the infill"))?;
    let words = s.elements.iter().find(|e| e.id == ge).and_then(|e| head_words(&e.bits)).ok_or_else(|| invalid("the infill's group element does not read"))?;
    let fe = words[6];
    let face = *super::grading_entity::grading_faces(doc, grading).and_then(|f| f.first().copied()).as_ref().ok_or_else(|| invalid("the infill names no face"))?;
    s.elements.retain(|e| e.id != ge && e.id != fe);
    // The last two given back: the next infill takes the same ids. Not when
    // another element's id lies between them.
    if ge.abs_diff(fe) == 1 && s.next_element == ge.max(fe) + 1 {
        s.next_element = ge.min(fe);
    }
    let bucket = hash_bucket(s.elements.len());
    s.elements.sort_by_key(|e| bucket(e.id));
    let refs = with_element_refs(&refs, &before, &s, &[])?;
    let (parcel, label_style) = grading_refs(doc, grading)?;
    let anchor = super::grading_entity::grading_anchor(doc, grading).ok_or_else(|| invalid("the infill keeps no anchor"))?;
    let Some(EntityType::Extended(x)) = doc.get_entity(grading) else { return Err(invalid("the infill is missing")) };
    let common = x.common.clone();
    let trailing = !matches!(&x.data, ExtendedEntityData::Civil(a) if a.typed_handles().len() == 5);
    let bits = s.emit();
    let strings = c.decode().strings;
    super::grading_edit::remove_grading(doc, grading)?;
    write_grading_refs(doc, common, parcel, label_style, &GradingSkeleton { section_counters: vec![face], ..face_skeleton() }, anchor, trailing)?;
    rewrite_object(doc, container, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    Ok(())
}

/// The group an infill grading fills a face for: a grading of its site
/// that names no edge and whose run names a group element (2, e, e).
pub fn infill_group(doc: &CadDocument, grading: Handle) -> Option<Handle> {
    let run = super::grading_entity::grading_run(doc, grading)?;
    (run[0] == 2 && run[1] == run[2]).then_some(())?;
    let filled = doc.objects.iter().any(|(h, o)| {
        matches!(o, ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE")
            && super::site::site_gradings(doc, *h).iter().any(|x| x.grading == grading && x.daylight_edge == 0 && x.footprint_edge == 0)
    });
    filled.then_some(())?;
    let lists_it = |o: &ObjectType| matches!(o, ObjectType::Civil(b) if b.dxf_name == "AECC_GRADING_GROUP" && b.typed_handles().iter().any(|r| r.0 == grading.value()));
    doc.objects.iter().find(|(_, o)| lists_it(o)).map(|(h, _)| *h)
}

/// The style an infill grading takes (its group block's).
pub fn infill_style(doc: &CadDocument, grading: Handle) -> Option<Handle> {
    let group = infill_group(doc, grading)?;
    let (container, _, _) = group_container(doc, group).ok()?;
    super::site::site_gradings(doc, container).into_iter().find(|x| x.grading == grading).map(|x| x.cut_style)
}

/// The site container of `group`'s site, read.
fn group_container(doc: &CadDocument, group: Handle) -> Result<(Handle, crate::classes::ToolsetObject, Container), DxfError> {
    let g = object(doc, group).filter(|o| o.dxf_name == "AECC_GRADING_GROUP").ok_or_else(|| invalid("the group is not a grading group"))?;
    let site = g.typed_handles().first().map(|r| Handle::new(r.0)).ok_or_else(|| invalid("the group names no site"))?;
    let mut found = doc.objects.iter().filter_map(|(h, o)| match o {
        ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE" && a.owner == site => Some((*h, a.clone())),
        _ => None,
    });
    let (h, c) = found.next().ok_or_else(|| invalid("the group's site keeps no container"))?;
    if found.next().is_some() {
        return Err(invalid("the group's site keeps two containers"));
    }
    let (data, start, end) = fields_of(&c).ok_or_else(|| invalid("the container's record is not one this crate reads"))?;
    let s = Container::parse(data, start, end).ok_or_else(|| invalid("the container's lists do not read"))?;
    Ok((h, c, s))
}

/// A grading record's site and label style references.
fn grading_refs(doc: &CadDocument, grading: Handle) -> Result<(Handle, Handle), DxfError> {
    match doc.get_entity(grading) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING" => {
                let r = a.typed_handles();
                Ok((Handle::new(r.get(1).map_or(0, |r| r.0)), Handle::new(r.get(4).map_or(0, |r| r.0))))
            }
            _ => Err(invalid("not a grading")),
        },
        _ => Err(invalid("not a grading")),
    }
}

/// Each element's references, by id, in the order `o` lists them.
fn element_slices(refs: &[Ref], o: &Orders) -> Option<Vec<(i32, Vec<Ref>)>> {
    let count = |l: &[(i32, usize)]| l.iter().map(|x| x.1).sum::<usize>();
    let mut at = count(&o.keys);
    let end = refs.len().checked_sub(count(&o.edges) + count(&o.faces))?;
    let mut out = Vec::new();
    for (id, n) in &o.elements {
        out.push((*id, refs.get(at..at + n)?.to_vec()));
        at += n;
    }
    (at == end).then_some(out)
}

/// The container's references with its elements' in the order `s` now
/// lists them: the old ones' moved from the order `before` gave, `new`
/// ones' as given.
fn with_element_refs(refs: &[Ref], before: &Orders, s: &Container, new: &[(i32, Vec<Ref>)]) -> Result<Vec<Ref>, DxfError> {
    if s.elements.iter().any(|e| element_refs(e).is_none()) {
        return Err(invalid("the container keeps an element whose references are not measured"));
    }
    let slices = element_slices(refs, before).ok_or_else(|| invalid("the container's element references do not follow its list"))?;
    let keys_end = before.keys.iter().map(|x| x.1).sum::<usize>();
    let elements_end = keys_end + slices.iter().map(|x| x.1.len()).sum::<usize>();
    let mut out = refs[..keys_end].to_vec();
    for e in &s.elements {
        let r = new.iter().chain(slices.iter()).find(|x| x.0 == e.id).ok_or_else(|| invalid("an element's references are missing"))?;
        out.extend(r.1.iter().copied());
    }
    out.extend_from_slice(&refs[elements_end..]);
    Ok(out)
}

/// The seven words of an element's head (see [`head`]).
fn head_words(bits: &[bool]) -> Option<[i32; 7]> {
    let data: Vec<u8> = bits.chunks(8).map(|c| c.iter().enumerate().fold(0, |v, (i, b)| v | u8::from(*b) << (7 - i))).collect();
    let mut b = Bits::new(&data, 0, bits.len());
    for _ in 0..4 {
        b.bit_long()?;
    }
    b.bit_double()?;
    let mut w = [0; 7];
    for x in &mut w {
        *x = b.bit_long()?;
    }
    Some(w)
}

/// The ring round graph face `face` with the face on its left (each side
/// of an edge's segments has its face, the left first): its nodes' points,
/// an arc's in even chords, as many as its length over `spacing` rounded
/// up (measured: a quarter of radius 10 in 2 at a spacing of 10 or 15, in
/// 4 at 4; a half of radius 15 in 5, 12 and 4), a line into the face run
/// out and back, and each other ring of the face (a line inside it
/// touching no edge, an island) joined to it by a line there and back to
/// its nearest point in sight. `None` for a face whose sides do not close.
fn face_ring(s: &Container, face: i32, spacing: f64) -> Option<FaceRing> {
    let mut sides: Vec<(i32, i32, f64)> = Vec::new();
    for e in &s.edges {
        // A closed edge's last point runs to its first.
        let wrap = (e.flags & 1 != 0).then(|| e.vertices.last().zip(e.vertices.first())).flatten();
        for w in e.vertices.windows(2).map(|w| (&w[0], &w[1])).chain(wrap) {
            let bulge = w.0.bulge.unwrap_or(0.0);
            let on = [w.0.left == face, w.0.right == face];
            for side in [on[0].then_some((w.0.node, w.1.node, bulge)), on[1].then_some((w.1.node, w.0.node, -bulge))].into_iter().flatten() {
                if side.0 != side.1 && !sides.contains(&side) {
                    sides.push(side);
                }
            }
        }
    }
    let point = |id: i32| s.nodes.iter().find(|n| n.id == id).map(|n| [n.x, n.y, n.z]);
    // The points each side runs through after its start, its end last.
    let runs = sides
        .iter()
        .map(|&(u, v, bulge)| {
            let (p, q) = (point(u)?, point(v)?);
            if bulge == 0.0 {
                return Some(vec![q]);
            }
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let k = (1.0 - bulge * bulge) / (4.0 * bulge);
            let (cx, cy) = ((p[0] + q[0]) / 2.0 - dy * k, (p[1] + q[1]) / 2.0 + dx * k);
            let (radius, start, sweep) = ((p[0] - cx).hypot(p[1] - cy), (p[1] - cy).atan2(p[0] - cx), 4.0 * bulge.atan());
            let n = ((radius * sweep.abs() / spacing).ceil() as usize).max(1);
            Some((1..=n).map(|i| {
                let t = i as f64 / n as f64;
                let a = start + sweep * t;
                if i == n { q } else { [cx + radius * a.cos(), cy + radius * a.sin(), p[2] + (q[2] - p[2]) * t] }
            }).collect())
        })
        .collect::<Option<Vec<Vec<P3>>>>()?;
    let angle = |p: P3, q: P3| (q[1] - p[1]).atan2(q[0] - p[0]);
    // Each side's next: the side out of its end nearest clockwise from
    // the way back (an arc's way: its chord there); the rings are the
    // runs round.
    let mut next = Vec::with_capacity(sides.len());
    for (i, &(u, v, _)) in sides.iter().enumerate() {
        let end = point(v)?;
        let back = angle(end, runs[i].iter().rev().nth(1).copied().or_else(|| point(u))?);
        let mut best: Option<(f64, usize)> = None;
        for (j, _) in sides.iter().enumerate().filter(|x| x.1 .0 == v) {
            let mut turn = (back - angle(end, runs[j][0])).rem_euclid(std::f64::consts::TAU);
            if turn < 1e-12 {
                turn = std::f64::consts::TAU;
            }
            if best.is_none_or(|b| turn < b.0) {
                best = Some((turn, j));
            }
        }
        next.push(best?.1);
    }
    let mut used = vec![false; sides.len()];
    let mut rings: Vec<Vec<P3>> = Vec::new();
    for first in 0..sides.len() {
        let mut ring = Vec::new();
        let mut k = first;
        while !used[k] {
            used[k] = true;
            ring.push(point(sides[k].0)?);
            ring.extend(&runs[k][..runs[k].len() - 1]);
            k = next[k];
        }
        if k != first && !ring.is_empty() {
            return None;
        }
        if !ring.is_empty() {
            rings.push(ring);
        }
    }
    let outer = (0..rings.len()).max_by(|i, j| ring_area(&rings[*i]).total_cmp(&ring_area(&rings[*j])))?;
    let mut ring = rings.swap_remove(outer);
    if ring_area(&ring) <= 0.0 {
        return None;
    }
    // The others, joined where nothing crosses the joining line.
    let crosses = |p: P3, q: P3, all: &[Vec<P3>]| {
        let side = |a: P3, b: P3, c: P3| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let same = |a: P3, b: P3| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
        all.iter().any(|r| (0..r.len()).any(|i| {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            !(same(a, p) || same(a, q) || same(b, p) || same(b, q)) && side(p, q, a) * side(p, q, b) < 0.0 && side(a, b, p) * side(a, b, q) < 0.0
        }))
    };
    while !rings.is_empty() {
        let all: Vec<Vec<P3>> = std::iter::once(ring.clone()).chain(rings.iter().cloned()).collect();
        let mut best: Option<(f64, usize, usize, usize)> = None;
        for (r, inner) in rings.iter().enumerate() {
            for (j, q) in inner.iter().enumerate() {
                for (i, p) in ring.iter().enumerate() {
                    let d = dist(*p, *q);
                    if best.is_none_or(|b| d < b.0) && !crosses(*p, *q, &all) {
                        best = Some((d, r, i, j));
                    }
                }
            }
        }
        let (_, r, i, j) = best?;
        let inner = rings.swap_remove(r);
        let mut joined: Vec<P3> = ring[..=i].to_vec();
        joined.extend(inner[j..].iter().chain(&inner[..=j]).copied());
        joined.extend(ring[i..].iter().copied());
        ring = joined;
    }
    let mut segments = Vec::new();
    for (side, run) in sides.iter().zip(&runs) {
        let mut from = point(side.0)?;
        for &to in run {
            segments.push([from, to]);
            from = to;
        }
    }
    Some((ring, segments))
}

/// Triangles flipped about their shared sides until none has the far
/// corner of its neighbour inside its circle (the plan's Delaunay cut),
/// the face's own `segments` kept.
// ponytail: a corner on a circle (a tie) keeps the cut ear clipping gave;
// the application's choice there follows its insertion order.
fn delaunay_flips(tris: &mut [[P3; 3]], segments: &[[P3; 2]]) {
    let same = |a: P3, b: P3| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
    let fixed = |a: P3, b: P3| segments.iter().any(|s| same(s[0], a) && same(s[1], b) || same(s[0], b) && same(s[1], a));
    let cross = |a: P3, b: P3, c: P3| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let in_circle = |a: P3, b: P3, c: P3, d: P3| {
        let m = |p: P3| [p[0] - d[0], p[1] - d[1], (p[0] - d[0]).powi(2) + (p[1] - d[1]).powi(2)];
        let (a, b, c) = (m(a), m(b), m(c));
        a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
    };
    for _ in 0..10 * tris.len() * tris.len() {
        let mut flip = None;
        'find: for i in 0..tris.len() {
            for k in 0..3 {
                let (a, b, c) = (tris[i][k], tris[i][(k + 1) % 3], tris[i][(k + 2) % 3]);
                if fixed(a, b) {
                    continue;
                }
                for j in (0..tris.len()).filter(|j| *j != i) {
                    let Some(m) = (0..3).find(|m| same(tris[j][*m], b) && same(tris[j][(m + 1) % 3], a)) else { continue };
                    let d = tris[j][(m + 2) % 3];
                    let scale = [a, b, c].iter().map(|p| dist(*p, d)).fold(1.0, f64::max).powi(4);
                    if in_circle(a, b, c, d) > 1e-9 * scale && cross(c, a, d) > 1e-9 && cross(d, b, c) > 1e-9 {
                        flip = Some((i, j, [c, a, d], [d, b, c]));
                        break 'find;
                    }
                }
            }
        }
        let Some((i, j, x, y)) = flip else { return };
        tris[i] = x;
        tris[j] = y;
    }
}

/// The signed area of a ring in plan (positive counter-clockwise).
fn ring_area(ring: &[P3]) -> f64 {
    let n = ring.len();
    (0..n).map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]).sum::<f64>() / 2.0
}

/// Whether point `p` is inside the ring (a line run out and back counts
/// twice and cancels).
fn in_ring(ring: &[P3], p: [f64; 2]) -> bool {
    let n = ring.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

/// A counter-clockwise ring cut in triangles (ears clipped in turn: a
/// corner that turns left with no other point of the ring in it or on
/// it), each counter-clockwise; `None` when no corner clips.
// ponytail: O(n³); faces keep tens of nodes.
fn ear_clip(ring: &[P3]) -> Option<Vec<[P3; 3]>> {
    let cross = |a: P3, b: P3, c: P3| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let same = |a: P3, b: P3| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
    let mut v = ring.to_vec();
    let mut out = Vec::new();
    while v.len() > 3 {
        let n = v.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            cross(a, b, c) > 1e-9 && v.iter().all(|&p| same(p, a) || same(p, b) || same(p, c) || cross(a, b, p) < 0.0 || cross(b, c, p) < 0.0 || cross(c, a, p) < 0.0)
        })?;
        out.push([v[(ear + n - 1) % n], v[ear], v[(ear + 1) % n]]);
        v.remove(ear);
    }
    if cross(v[0], v[1], v[2]) > 1e-9 {
        out.push([v[0], v[1], v[2]]);
    }
    // A sliver leaves nothing to fill.
    (!out.is_empty()).then_some(out)
}

/// An infill's solid: one lump and shell whose faces are the triangles,
/// each plane and counter-clockwise, sharing their edges (two coedges, one
/// each way, partners) and corners (as the application writes the face).
fn infill_solid(triangles: &[[P3; 3]], g: &GradeInfill) -> Vec<u8> {
    let mut s = Solid(vec![AsmClass::AsmHeader { version: "231.0.0.65535".into() }, AsmClass::Body { head: -1, first_lump: 2, tail: [-1, -1] }]);
    let (lump, shell) = (s.reserve(), s.reserve());
    let faces: Vec<i32> = triangles.iter().map(|_| s.reserve()).collect();
    s.set(lump, AsmClass::Lump { head: -1, next_lump: -1, shell, body: 1 });
    s.set(shell, AsmClass::Shell { head: [-1, -1, -1], first_face: faces[0], mid: -1, lump });
    let mut vertices: Vec<(P3, i32)> = Vec::new();
    // Each edge by its corners' vertices: the edge and its first coedge.
    let mut edges: Vec<((i32, i32), i32, i32)> = Vec::new();
    let cross = |p: P3, q: P3| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
    for (i, t) in triangles.iter().enumerate() {
        let normal = unit(cross(sub(t[1], t[0]), sub(t[2], t[1])));
        let origin = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
        let surface = s.add(AsmClass::PlaneSurface { head: -1, origin, normal, u_direction: unit([normal[2], 0.0, -normal[0]]), unknown: [false; 5] });
        let lp = s.reserve();
        s.set(faces[i], AsmClass::Face { prev: -1, next: faces.get(i + 1).copied().unwrap_or(-1), first_loop: lp, shell, mid: -1, surface, sense: false, side: false, third_sense: None });
        let corner: Vec<i32> = t.iter().map(|p| match vertices.iter().find(|v| v.0 == *p) {
            Some(v) => v.1,
            None => {
                let v = s.reserve();
                vertices.push((*p, v));
                v
            }
        }).collect();
        let mut ring_edges = [0; 3];
        let mut senses = [false; 3];
        let mut fresh = [false; 3];
        for k in 0..3 {
            let (a, b) = (corner[k], corner[(k + 1) % 3]);
            match edges.iter().find(|e| e.0 == (b, a)) {
                Some(e) => (ring_edges[k], senses[k]) = (e.1, true),
                None => (ring_edges[k], fresh[k]) = (s.reserve(), true),
            }
        }
        let co = s.ring((lp, faces[i]), &ring_edges, &senses);
        for k in 0..3 {
            let (a, b) = (corner[k], corner[(k + 1) % 3]);
            if fresh[k] {
                let (p, q) = (t[k], t[(k + 1) % 3]);
                let length = dist(p, q);
                s.edge(ring_edges[k], a, 0.0, b, length, co[k], AsmClass::StraightCurve { head: -1, origin: p, direction: unit(sub(q, p)), parameter_range: Some((0.0, length)) });
                edges.push(((a, b), ring_edges[k], co[k]));
                for (v, end, at) in [(a, false, p), (b, true, q)] {
                    if matches!(s.0[v as usize], AsmClass::Point { .. }) {
                        s.vertex(v, ring_edges[k], end, at);
                    }
                }
            } else if let Some(&(_, _, other)) = edges.iter().find(|e| e.0 == (b, a)) {
                for (x, y) in [(co[k], other), (other, co[k])] {
                    if let AsmClass::Coedge { partner, .. } = &mut s.0[x as usize] {
                        *partner = y;
                    }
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
            fill_style: Handle::NULL,
            left: true,
            target: GradeTarget::Distance { distance: 10.0, slope: 0.5 },
            daylight: Vec::new(),
            layer: String::new(),
            user: String::new(),
            now: 1.7e9,
            utc_offset: 0,
            product: "acadrust".into(),
            anchor: [0.0; 3],
            second_anchor: None,
            range: None,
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
                renamed: None,
                inward: false,
                footprint: 1,
                word: LEFT_WORD,
                quads,
                corners,
                inner,
                start: 0.0,
                length: 100.0,
                anchor: [0.0; 3],
                split: None,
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
                vacant: Vec::new(),
                next_face: 1,
                faces: Vec::new(),
                rest: Vec::new(),
            };
            c.write(&n, &g);
            assert_eq!(graph_refs(&c.elements[0].bits), Some(expected));
        }
    }

    /// An infill's triangles cover the face, a loose line's ends among
    /// their corners, and its solid closes round them: each inner edge has
    /// two coedges that name each other, each outer one a lone coedge.
    #[test]
    fn an_infill_covers_its_face_and_shares_its_inner_edges() {
        let p = |x: f64, y: f64| [x, y, 10.0 + x / 10.0];
        // A square with a line into it from its lower left corner.
        let ring = vec![p(0.0, 0.0), p(4.0, 4.0), p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
        assert!((ring_area(&ring) - 100.0).abs() < 1e-9);
        assert!(in_ring(&ring, [9.0, 5.0]) && !in_ring(&ring, [11.0, 5.0]));
        let line = [p(0.0, 0.0), p(4.0, 4.0)];
        let mut triangles = ear_clip(&ring).expect("it cuts");
        delaunay_flips(&mut triangles, &[line]);
        let area: f64 = triangles.iter().map(|t| ring_area(t)).sum();
        assert!((area - 100.0).abs() < 1e-9, "{area}");
        assert!(triangles.iter().all(|t| ring_area(t) > 0.0));
        let sides: Vec<[P3; 2]> = triangles.iter().flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]).collect();
        assert!(sides.contains(&line), "the line stays a side");
        let shared = sides.iter().filter(|s| sides.contains(&[s[1], s[0]])).count();
        assert_eq!((triangles.len(), sides.len() - shared), (4, 4));

        let g = GradeInfill { group: Handle::NULL, style: Handle::NULL, pick: [9.0, 5.0], now: 1.7e9, utc_offset: 0, product: "acadrust".into() };
        let solid = crate::entities::acis::asm_sab::AsmSabReader::read(&infill_solid(&triangles, &g)).expect("it reads back");
        let count = |f: fn(&AsmClass) -> bool| solid.entities.iter().filter(|e| f(&e.class)).count();
        assert_eq!(count(|c| matches!(c, AsmClass::Face { .. })), 4);
        assert_eq!(count(|c| matches!(c, AsmClass::Coedge { .. })), 12);
        assert_eq!(count(|c| matches!(c, AsmClass::Coedge { partner, .. } if *partner >= 0)), shared);
        // Nothing to fill in a sliver.
        assert!(ear_clip(&[p(0.0, 0.0), p(1.0, 0.0), p(2.0, 0.0)]).is_none());
    }

    /// A grading taken back when a drawing is opened and written again on
    /// save: as it was onto the same site, and with its new edges once a
    /// feature line drawn in between took its old ones.
    #[test]
    fn a_grading_written_again_names_its_own_edges() {
        use super::super::site::{add_feature_line, add_site};
        use crate::types::Vector3;
        let mut doc = CadDocument::new();
        // The group's record is edited in place in the form the stages show:
        // its class numbered below 0x2F0, its handles of two bytes.
        doc.classes = Default::default();
        while doc.allocate_handle().value() < 0x1000 {}
        let site = add_site(&mut doc, "Site", "").unwrap();
        let line = |doc: &mut CadDocument, name: &str, y: f64| add_feature_line(doc, site, name, &[Vector3::new(0.0, y, 10.0), Vector3::new(100.0, y, 10.0)], None).unwrap();
        line(&mut doc, "First", -500.0);
        let footprint = line(&mut doc, "Footprint", 0.0);
        let [tree, group, style, criteria] = [0; 4].map(|_| doc.allocate_handle());
        // The empty group as the application saves it.
        put_object(&mut doc, "AECC_GRADING_GROUP", group, tree, Vec::new(), |w| {
            for v in [0x8000_0007_u32 as i32, 0, 0, 0x40] {
                w.write_bit_long(v);
            }
            bits(w, &"0".repeat(52));
            bits(w, "10001000000001101011011101011011110111111001111101001110011101010101000111111");
        }, Body { refs: vec![soft_pointer(site.value())], strings: vec!["Group".into(), String::new()] }).unwrap();
        // No writer makes these two from nothing: their classes are the
        // drawing's.
        doc.classes.add_or_update(crate::classes::DxfClass::new("AECC_GRADING_STYLE", "AeccDbGradingStyle"));
        doc.classes.add_or_update(crate::classes::DxfClass::new("AECC_GRADING_CRITERIA", "AeccDbGradingCriteria"));
        put_object(&mut doc, "AECC_GRADING_STYLE", style, tree, Vec::new(), |w| w.write_bit_long(0), Body { refs: Vec::new(), strings: vec!["Style".into()] }).unwrap();
        let target = GradeTarget::Distance { distance: 20.0, slope: 0.5 };
        let mut keys = vec![(0x0D03_3001, KeyValue::Long(target.code()))];
        keys.extend(target.copy_keys().iter().map(|&id| match id {
            0x3004 | 0x3121 | 0x3122 => (0x0203_0000 | u32::from(id), KeyValue::Double(1.0)),
            0x101E | 0x101F => (0x1303_0000 | u32::from(id), KeyValue::Raw(0)),
            _ => (0x0D03_0000 | u32::from(id), KeyValue::Long(0)),
        }));
        let body = CriteriaBody { head: 1, first: Vec::new(), second: Vec::new(), tail_bit: true, tail: Vec::new(), keys };
        put_object(&mut doc, "AECC_GRADING_CRITERIA", criteria, tree, Vec::new(), |w| body.write(w), Body { refs: vec![soft_pointer(0)], strings: vec!["Criteria".into(), String::new()] }).unwrap();
        let g = GradeToDistance {
            feature_line: footprint,
            group,
            criteria,
            style,
            fill_style: Handle::NULL,
            left: true,
            target,
            daylight: vec![[0.0, 20.0, 20.0], [100.0, 20.0, 20.0]],
            layer: "0".into(),
            user: String::new(),
            now: 1.7e9,
            utc_offset: 0,
            product: "acadrust".into(),
            anchor: [50.0, 10.0, 15.0],
            second_anchor: None,
            range: None,
        };
        let grading = add_grading_to_distance(&mut doc, &g).unwrap();
        assert_eq!(grading_criteria_of(&doc, grading), Some(criteria));
        assert_eq!(grading_criteria_of(&doc, footprint), None, "a feature line is no grading");
        let written = doc.clone();
        let kept = remove_grading_to_distance_keeping(&mut doc, grading, &g).unwrap();
        let civil = |doc: &CadDocument, h: Handle| match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => Some(a.clone()),
                _ => None,
            },
            _ => None,
        };
        let edge = |doc: &CadDocument, h: Handle| -> Option<i32> { civil(doc, h)?.feature_line_edge() };

        let mut same = doc.clone();
        assert_eq!(add_grading_to_distance_as(&mut same, &GradeToDistance { now: 1.8e9, ..g.clone() }, Some(&kept)).unwrap(), grading);
        for h in kept.lines.iter().chain([&grading]) {
            assert_eq!(same.get_entity(*h), written.get_entity(*h));
        }
        let container = Handle::new(civil(&written, footprint).and_then(|a| a.feature_line_container()).unwrap());
        for h in [container, criteria, kept.copy] {
            assert_eq!(same.objects.get(&h), written.objects.get(&h));
        }

        let drawn = line(&mut doc, "Drawn since", 900.0);
        assert_eq!(edge(&doc, drawn), edge(&written, kept.lines[0]), "the new line takes the edge id that came free");
        assert_eq!(add_grading_to_distance_as(&mut doc, &g, Some(&kept)).unwrap(), grading);
        let site_grading = super::super::site::site_gradings(&doc, container).into_iter().find(|x| x.grading == grading).unwrap();
        let edges: Vec<_> = kept.lines.iter().map(|h| edge(&doc, *h).unwrap()).collect();
        assert_eq!(edges, [site_grading.daylight_edge, site_grading.start_edge, site_grading.end_edge]);
        assert!(!edges.contains(&edge(&doc, drawn).unwrap()));
    }
}
