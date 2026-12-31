//! Sites (`AECC_PARCEL` records named `AeccImpFace` without a site of
//! their own), their containers and the alignments on them.
//!
//! The named gap of this module: moving a parcel between sites is not
//! written. The application erases the moved parcel's record and rebuilds
//! it under the new site (a different class body), re-solves the source
//! site — erasing two further parcels in the captured 2026-12-13 move —
//! and stamps the new site's record with the creating user's name (session
//! data). The capture-gated test
//! `the_captured_site_move_maps_what_the_application_changes` records the
//! mapped delta; [`add_site`] writes its own, four-text site form.
//!
//! The named gap of this module: erasing a parcel is not written. The
//! application removes the parcel's record entirely, edits its member list
//! in the site's record and flips two unnamed body bits of one shared lot
//! line (the freed side's mark) — the captured 2026-12-13 erase proves each
//! fact in `the_captured_parcel_erase_maps_what_the_application_changes`,
//! and the two lot-line bits are not derived from any typed input.

use super::stormwater::graphic_image;
use super::arrangement::{build, build_keeping, Arrangement, Input};
use super::alignment::{default_style as alignment_style, elements, solve, write_alignment, PathPoint, VertexCurve, ARC_EDGE};
use super::groups::bucket_insert;
use super::intersection::qualify_civil_removal;
use super::support::*;
use super::default_styles::{ensure_site_styles, KEY_FEATURE_LINE_STYLES, KEY_PARCEL_STYLES};
use super::tree::{ensure_alignment_tree, DEFAULT_STYLE_ID, KEY_STYLES};
use crate::classes::ToolsetObject;
use crate::classes::aec::civil::alignment::same_solved_point;
use crate::classes::aec::civil::FeatureStyleRoot;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::types::{Handle, Vector2, Vector3};
use crate::CadDocument;

mod parcel_edit;
pub use parcel_edit::{dissolve_parcel_union, lot_line_pieces, parcel_at, remove_lot_line_piece, set_lot_line, raise_lot_line, lot_line_attachment, union_parcels, LotLinePiece};

/// Root key of the node that lists the sites.
const KEY_SITES: i32 = 2;
/// First text id given to a written site (kept apart from the other
/// writers' ids).
const FIRST_SITE_TAG: u32 = 0x8004_0001;

/// The default style of the style tree's collection `key`: its child with
/// the default style id (30), or its only child; a collection whose styles
/// are all named lists its default as the first soft pointer after them
/// (WC64base).
pub(super) fn default_style_of(doc: &CadDocument, key: i32) -> Option<u64> {
    let tree = read_node(doc, root_node(doc, KEY_STYLES)?)?;
    let head = tree.children.iter().find(|c| c.0 == key)?.1;
    let o = object(doc, Handle::new(head))?;
    let (data, start, end) = fields_of(o)?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    b.bit_long()?;
    let n = usize::try_from(b.bit_long()?).ok()?;
    let keys = (0..n).map(|_| b.bit_long()).collect::<Option<Vec<_>>>()?;
    let at = keys.iter().position(|k| *k == DEFAULT_STYLE_ID).or((n == 1).then_some(0));
    let at = match at {
        Some(at) => at,
        None => n + o.typed_handles().get(n..)?.iter().position(|r| r.1 == 4)?,
    };
    o.decode().handles.get(at).copied().filter(|h| *h != 0)
}

/// The style named `name` (any case) of the style tree's collection
/// `key`, when the drawing has one.
pub(super) fn named_style(doc: &CadDocument, key: i32, name: &str) -> Option<u64> {
    let tree = read_node(doc, root_node(doc, KEY_STYLES)?)?;
    let head = tree.children.iter().find(|c| c.0 == key)?.1;
    let node = read_node(doc, Handle::new(head))?;
    let text = |k: i32| k as u32 & 0x8000_0000 != 0;
    node.children.iter().filter(|c| text(c.0)).zip(&node.names).find(|(_, s)| s.eq_ignore_ascii_case(name)).map(|(c, _)| c.1).filter(|h| *h != 0)
}

/// The node of the sites:
///
/// ```text
/// BS 0x04BE, BL 2, BL 0 (no children), BL n, n x BL site text id,
/// BL 32, 3 bits 001
/// references: n x site (soft pointer), soft pointer 0, then the node's
///   own (hard pointers: the default parcel area and segment label styles)
/// texts: "", the site names
/// ```
pub(super) struct SiteNode {
    pub sites: Vec<(i32, u64, String)>,
    pub own: Vec<Ref>,
}

pub(super) fn read_site_node(doc: &CadDocument, node: Handle) -> Option<SiteNode> {
    let o = object(doc, node)?;
    let (data, start, end) = fields_of(o)?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    (b.bit_long()? == KEY_SITES && b.bit_long()? == 0).then_some(())?;
    let n = usize::try_from(b.bit_long()?).ok()?;
    let keys = (0..n).map(|_| b.bit_long()).collect::<Option<Vec<_>>>()?;
    (b.bit_long()? == 32 && b.bits_value(3)? == 1 && b.pos == end).then_some(())?;
    let refs = o.typed_handles();
    let strings = o.decode().strings;
    (refs.len() > n && strings.len() == n + 1).then_some(())?;
    let kind = |k: u8| if k == 4 { DwgReferenceType::SoftPointer } else { DwgReferenceType::HardPointer };
    Some(SiteNode {
        sites: keys.into_iter().zip(refs.iter().map(|r| r.0)).zip(strings[1..].iter().cloned()).map(|((k, h), s)| (k, h, s)).collect(),
        own: refs[n + 1..].iter().map(|(h, k)| Ref(kind(*k), *h)).collect(),
    })
}

pub(super) fn write_site_node(doc: &mut CadDocument, node: Handle, owner: Handle, n: &SiteNode) -> Result<(), DxfError> {
    let mut refs: Vec<Ref> = n.sites.iter().map(|s| soft_pointer(s.1)).collect();
    refs.push(soft_pointer(0));
    refs.extend(n.own.iter().copied());
    let mut strings = vec![String::new()];
    strings.extend(n.sites.iter().map(|s| s.2.clone()));
    put_object(
        doc,
        "AECC_PARCEL_NODE",
        node,
        owner,
        Vec::new(),
        |w| {
            w.write_bit_long(KEY_SITES);
            w.write_bit_long(0);
            w.write_bit_long(n.sites.len() as i32);
            for s in &n.sites {
                w.write_bit_long(s.0);
            }
            w.write_bit_long(32);
            bits(w, "001");
        },
        Body { refs, strings },
    )
}

/// The site record:
///
/// ```text
/// BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04, B 0, BL site text id,
/// 3 bits 101
/// RC 6 keys: 0x10008018, 0x10008017 (layers), 0x0D00800A BL 0,
///   0x10008016 (layer), 0x02008022 BD 0.1, 0x0200800B BD 5.0
/// BL 0 (one-byte form), 121 zero bits
/// 6 x BD 0, BL 0, BL 99, BL 0, BL 0, BL 1, BL 1, BL 1, B 0, BS 0x04BE
/// references: the three layers (hard pointers), soft pointer 0, the node
///   of the sites (hard), the container (hard ownership), the parcel style
///   (hard), hard pointer 0, the parcel style twice (hard)
/// texts: "AeccImpFace", "", name, description
/// ```
///
/// The run after the keys is the application's cache of what the site
/// holds: once an alignment joins the site it saves other values there,
/// but it opens a site written with the empty-site values whatever its
/// container holds (E-T1) and saves its own.
// ponytail: the 121 zero bits and the cache run are written as the
// application writes them for an empty site (WT01, kavsak); name their
// fields once a writer needs them.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub(super) fn write_site(doc: &mut CadDocument, common: EntityCommon, tag: u32, name: &str, description: &str, layer: u64, node: Handle, container: Handle, style: u64) -> Result<Handle, DxfError> {
    let byte = |w: &mut crate::io::dwg::dwg_stream_writers::DwgMergedWriter, v: u8| bits(w, &format!("{v:08b}"));
    let refs = vec![
        hard_pointer(layer),
        hard_pointer(layer),
        hard_pointer(layer),
        soft_pointer(0),
        hard_pointer(node.value()),
        Ref(DwgReferenceType::HardOwnership, container.value()),
        hard_pointer(style),
        hard_pointer(0),
        hard_pointer(style),
        hard_pointer(style),
    ];
    let strings = vec!["AeccImpFace".to_string(), String::new(), name.to_string(), description.to_string()];
    put_entity(
        doc,
        "AECC_PARCEL",
        common,
        |w| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                w.write_bit_long(v);
            }
            w.write_bit(false);
            w.write_bit_long(tag as i32);
            bits(w, "101");
            byte(w, 6);
            w.write_bit_long(0x1000_8018);
            w.write_bit_long(0x1000_8017);
            w.write_bit_long(0x0D00_800A);
            w.write_bit_long(0);
            w.write_bit_long(0x1000_8016);
            w.write_bit_long(0x0200_8022);
            w.write_bit_double(0.1);
            w.write_bit_long(0x0200_800B);
            w.write_bit_double(5.0);
            bl_byte(w, 0);
            bits(w, &"0".repeat(121));
            for _ in 0..6 {
                w.write_bit_double(0.0);
            }
            for v in [0, 99, 0, 0, 1, 1, 1] {
                w.write_bit_long(v);
            }
            w.write_bit(false);
            w.write_bit_short(VERSION);
        },
        Body { refs, strings },
    )
}

/// A member of a site: an alignment (its solved path, elevations 0), a
/// feature line (its points with their elevations) or a lot line (a
/// parcel segment, open or closed).
#[derive(Clone)]
pub(super) struct Member {
    handle: u64,
    path: Vec<PathPoint>,
    elevations: Vec<f64>,
    /// Which points are elevation points (never the ends).
    elevation_points: Vec<bool>,
    kind: MemberKind,
    /// Node ids and elevation point keys the container gave the points
    /// (0, or none listed, for a point that gets the next free one).
    ids: Vec<(i32, i32)>,
    /// What a container read gave the member's edge besides.
    read: Option<ReadEdge>,
    /// A closed feature line (edge flag 1, its first point repeated last;
    /// a lot line keeps it in its kind).
    closed: bool,
}

/// What a container read gave a member's edge: its flags, each of the
/// member's points' flags and the nodes other members' crossings added to
/// it (point, id, flags). The application's marks no rule here reproduces
/// are kept: edge flag 0x800 and the last point's flag 8 with it (WF04),
/// the newest member's point flags 0x10 and 0x20 while it is the newest
/// (WP08, WP09) and those of the nodes crossings added (WP04, WP05).
#[derive(Clone)]
pub(super) struct ReadEdge {
    flags: i32,
    points: Vec<i32>,
    /// The elevations of the nodes in `inserted`, in its order.
    inserted_z: Vec<f64>,
    /// The member's points (by index) that lose the follow marks 0x30:
    /// the point after a PI the application deleted (measured: its flags
    /// 2 until the container is written again for another edit).
    plain: Vec<usize>,
    inserted: Vec<(Vector2, i32, i32)>,
    /// An alignment's path solved from its record when its edge has no
    /// points (moved onto the site), for the crossing checks.
    shape: Vec<PathPoint>,
}

/// What a container read keeps when written again: its next free node id
/// and elevation point key (0 when written anew: ids and keys from 1),
/// whether its outside face has lost flag 8 (once a member has an
/// elevation point or its elevations were edited: WF11), and the outside
/// face's flags when no member has points (0 for no outside face).
#[derive(Clone, Default)]
pub(super) struct NextIds {
    node: i32,
    key: i32,
    edited: bool,
    outside: i32,
    /// The references before the default feature line style at the end
    /// (none in most containers; other feature line styles and empty
    /// slots in others: WC64base); the list after the faces starts with
    /// their count, the style's included.
    styles: Vec<Ref>,
    /// The outside face's entries read (node id, index, the node's number
    /// of half-edges then).
    outside_entries: Vec<(i32, i32, usize)>,
    /// The faces' entries read (face id, entries by node id).
    face_entries: Vec<(i32, Vec<(i32, i32)>)>,
    /// The gradings of faces no parcel covers, by face id: the second
    /// reference of the face's slot (acadrust#1012).
    gradings: Vec<(i32, u64)>,
    /// The container lists no feature line style after its faces (the
    /// count word before the tail's ones is 0): the form Civil 3D 2027
    /// saved in acadrust#1012's `parcel-free-double-crossing.dwg`.
    unstyled: bool,
    /// The edge ids the container gave its members, in member order (none
    /// when written anew: ids 1..n), and its next free edge id: the
    /// application does not reuse the id of a member that left (a removed
    /// lot line, or one a removed piece opened or split).
    edge_ids: Vec<i32>,
    /// A graded site's elevation-point table and element list as read
    /// (their bits), the references they keep and its parcels as read:
    /// written back as is (see [`write_container_arranged`]).
    elements: Option<(Vec<bool>, Vec<Ref>, Vec<u64>)>,
    /// A graded site's members' key list and three closing lists as
    /// read, by edge id (its gradings' table keys and edges: see
    /// `topology::edge_body`).
    closing: Vec<(i32, [Vec<i32>; 4])>,
    /// The positions, among the container's edge slots, of the slots its
    /// removed members left (a lone `BL 2` each): written back where they
    /// were while the members stay the ones read.
    vacant: Vec<usize>,
    /// The buckets of the node table read (0 for a new container).
    node_buckets: usize,
    /// The edge and node ids in the order the container read lists them:
    /// within a bucket the table keeps the order its entries came in, a
    /// bucket split or merged again its entries' order kept (measured: a
    /// site whose erased gradings' slots went lists 32 48 24 40 56 in its
    /// first bucket); entries the change adds follow in their buckets.
    edge_listed: Vec<i32>,
    node_listed: Vec<i32>,
    next_edge: i32,
    /// The lot lines the layout tools attached and the next free id of
    /// their records (see [`crate::classes::aec::civil::LotLineAttachment`]).
    attachments: Vec<crate::classes::aec::civil::LotLineAttachment>,
    attachment_next: i32,
    /// The parcel numbering read, `(next manual, next automatic)` area
    /// counters (none when written anew: 1 and one past the parcels).
    counters: Option<(i32, i32)>,
    /// The numbers of the site's parcels, the list the container keeps
    /// after the counters (none when unknown: 1 to the number of parcels).
    numbers: Vec<i32>,
    /// A siteless feature line's own container: its text id under the
    /// node of the siteless companions and its 32-digit name (see
    /// [`add_feature_line_with`]).
    companion: Option<(u32, String)>,
    /// The words a site container carries as read (see
    /// [`crate::classes::aec::civil::ContainerFrame`]): the head's first word,
    /// the ten after the parcel counters (none when written anew: ten 1s)
    /// and the next free face id of a container without members.
    head: i32,
    counter_words: Vec<i32>,
    next_face: i32,
    /// The member a change came from and how it came (see [`Marks`]):
    /// the edge and point marks it leaves on itself and on the members it
    /// meets.
    actor: Option<usize>,
    marks: Marks,
    /// The faces' ids as read where they are not those the arrangement
    /// replays (`(replayed, read)`; empty when they are), and the next
    /// free face id the arrangement and the record give the faces after
    /// them (a drawn feature line skips ids: see [`drawn_numbering`]).
    face_map: Vec<(i32, i32)>,
    face_next: (i32, i32),
    /// The faces (index) whose id the new line's splits leave with the
    /// part through a point (see [`split_keepers`]), and the faces'
    /// entries read it splits by (see [`build_keeping`]).
    face_keep: Vec<(usize, Vector2)>,
    face_read: Vec<(usize, Vec<(usize, usize)>)>,
    /// The face ids in the order the application holds the container's
    /// faces before the change: as listed when this session wrote the
    /// container, else as opening the drawing rebuilt the table — in the
    /// order the stored edges' points first name them (measured: c20,
    /// o6, x2r and xn4 opened and saved again with a line that meets
    /// nothing). Faces the change adds follow in their buckets.
    face_rank: Vec<i32>,
    /// The ids a drawn line takes (see [`drawn_numbering`]).
    drawn: Option<Drawn>,
    /// The ids of the parts of faces no parcel covers that the new line
    /// split (see `split_kept`).
    split_faces: Vec<i32>,
    /// The ids of the parts that keep a split face's object (see
    /// [`split_holders`]): a drawn line's point starting a segment between
    /// two parts loses 0x20 where the part on its first side keeps the
    /// object, else 0x10 (measured: a rectangle split across both ways,
    /// in both directions, and through two of its corners).
    split_kept: Vec<i32>,
}

/// The node and face ids DRAWFEATURELINE leaves, after the next free ones
/// the container had: the line's points', the first of its crossings'
/// (in the order the line found them) and the nodes taken, the faces'
/// ids skipped and taken.
#[derive(Clone, Default)]
pub(super) struct Drawn {
    own: Vec<i32>,
    crossings: i32,
    nodes: i32,
    face_skip: i32,
    faces: i32,
    /// The line whose point the drawn line starts or ends on (member,
    /// whether at the drawn line's end), and the first of the ids its last
    /// put gave its crossings and the faces it split (see [`met_line`]).
    met: Option<(usize, bool)>,
    met_crossings: i32,
    met_faces: i32,
}

/// The feature line (member) whose own point the last member, being
/// drawn, starts on, else ends on (whether at its end).
fn met_line(members: &[Member]) -> Option<(usize, bool)> {
    let k = members.len() - 1;
    let line = &members[k];
    let near = |p: Vector2, q: Vector2| (p - q).length() <= 1e-9 * (1.0 + p.x.abs().max(p.y.abs()));
    let on = |p: Vector2| (0..k).find(|o| members[*o].kind == MemberKind::FeatureLine && members[*o].path.iter().any(|q| near(q.0, p)));
    let first = line.path.first()?.0;
    let last = line.path.last()?.0;
    on(first).map(|o| (o, false)).or_else(|| on(last).filter(|_| !line.closed()).map(|o| (o, true)))
}

/// The crossing nodes on member `o`'s edge, along it: the nodes it holds
/// as inserted that no edge holds as its own point.
fn crossings_on(a: &Arrangement, o: usize) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for v in a.edges[o].vertices.iter().filter(|v| v.inserted) {
        let i = v.node as usize - 1;
        if !out.contains(&i) && !a.edges.iter().any(|e| e.vertices.iter().any(|u| u.node == v.node && !u.inserted)) {
            out.push(i);
        }
    }
    out
}

/// The ids DRAWFEATURELINE gives the last of `members`: each point takes
/// the next free node id when it is placed (the first two once the first
/// segment is), and the command puts the line on the site again several
/// times as it goes, each time with new ids for all its crossings and the
/// faces it makes: four times after the first segment and three after
/// each later one when the segment starts at elevation 0, a time less
/// otherwise, and once more when the line is closed; the last time's ids
/// stay (measured in the template's `Site` over two crossed lines: one
/// to four segments, crossings on any of them, lines crossing themselves,
/// closed lines, start elevations 0 and 10). A point on another line's
/// node takes no id; a line started or ended on another feature line's
/// point puts that line on the site again after the second put of the
/// first segment (with new ids for its crossings and the faces it splits),
/// and, ended on it, once more at the end (measured: lines from a line's
/// end and from its inner point across others, the same lines drawn back,
/// and a line ended on a line's end).
// ponytail: the event counts are measured for straight segments typed in
// order; an arc segment or a rise the command solves is taken alike.
fn drawn_numbering(members: &[Member], outside: i32) -> Result<Drawn, DxfError> {
    let k = members.len() - 1;
    let line = &members[k];
    let n = line.path.len();
    let before = arrangement_of(&members[..k], outside)?;
    // The crossings and the faces the line's first `j` points make.
    let state = |j: usize, closed: bool| -> Result<(i32, i32), DxfError> {
        let a = drawn_state(members, outside, j, closed)?;
        let edge = &a.edges[k];
        let mut own: Vec<i32> = edge.vertices.iter().filter(|v| !v.inserted && v.node as usize > before.nodes.len()).map(|v| v.node).collect();
        own.sort_unstable();
        own.dedup();
        Ok(((a.nodes.len() - before.nodes.len() - own.len()) as i32, a.next_face - before.next_face))
    };
    let near = |p: Vector2, q: Vector2| (p - q).length() <= 1e-9 * (1.0 + p.x.abs().max(p.y.abs()));
    let mut d = Drawn { met: met_line(members), ..Drawn::default() };
    let place = |d: &mut Drawn, i: usize| {
        d.own.push(d.nodes);
        if !before.nodes.iter().any(|q| near(q.0, line.path[i].0)) {
            d.nodes += 1;
        }
    };
    place(&mut d, 0);
    place(&mut d, 1);
    let event = |d: &mut Drawn, (crossings, faces): (i32, i32)| {
        d.crossings = d.nodes;
        d.nodes += crossings;
        d.face_skip = d.faces;
        d.faces += faces;
    };
    // The met line put again: its crossings and the faces it splits.
    let reput = |d: &mut Drawn, j: usize| -> Result<(), DxfError> {
        let Some((o, _)) = d.met else { return Ok(()) };
        let a = drawn_state(members, outside, j, false)?;
        let others: Vec<Member> = members.iter().enumerate().filter(|(i, _)| *i != o).map(|(_, m)| m.clone()).collect();
        let b = drawn_state(&others, outside, j, false)?;
        d.met_crossings = d.nodes;
        d.nodes += crossings_on(&a, o).len() as i32;
        d.met_faces = d.faces;
        d.faces += a.faces.len().saturating_sub(b.faces.len()) as i32;
        Ok(())
    };
    // ponytail: the put of the met line inside the events is measured for
    // lines of one segment; a longer line is taken to put it during its
    // first segment's (from its start) or last segment's (to its end).
    let at_end = d.met.map(|m| m.1);
    for j in 2..=n {
        if j > 2 {
            place(&mut d, j - 1);
        }
        let times = drawn_times(line, j);
        let made = state(j, false)?;
        for t in 0..times {
            event(&mut d, made);
            if t == 1 && ((j == 2 && at_end == Some(false)) || (j == n && at_end == Some(true))) {
                reput(&mut d, j)?;
            }
        }
    }
    if line.closed {
        event(&mut d, state(n, true)?);
    }
    if at_end == Some(true) {
        reput(&mut d, n)?;
    }
    Ok(d)
}

/// The key a new line's crossing `i` (a node index) takes from the segment
/// of another line it splits: the id of the node the segment starts at
/// (passing the line's other crossings `mine`), then the line's index.
fn split_key(a: &Arrangement, k: usize, mine: &[usize], node_ids: &[i32], i: usize) -> (i32, usize) {
    a.edges
        .iter()
        .enumerate()
        .filter(|(o, _)| *o != k)
        .filter_map(|(o, edge)| {
            let at = edge.vertices.iter().position(|v| v.node as usize - 1 == i)?;
            let start = edge.vertices[..at].iter().rev().find(|v| !mine.contains(&(v.node as usize - 1)))?;
            Some((node_ids[start.node as usize - 1], o))
        })
        .min()
        .unwrap_or((i32::MAX, usize::MAX))
}

/// The order a line from objects' new crossings (node indices) take their
/// ids in: of a piece of the line's points (the whole line first), the one
/// lowest in plan (by x, then y) on the boundary of the face the piece
/// starts into, as the site was before the line, splits it first, then the
/// part before it, then the part after it (measured: lines from objects
/// across one to seven lines each way, from and to the outside or inside a
/// face, through another line's node and twice across a line's loose
/// stretch).
fn piece_order(a: &Arrangement, before: &Arrangement, k: usize, new: &[usize]) -> Vec<usize> {
    let line = &a.edges[k].vertices;
    let at = |n: i32| a.nodes[n as usize - 1].0;
    // ponytail: the segments before are taken as chords; arcs' crossings
    // are not measured.
    /// The faces a line's vertex touches, and the (entered, left) faces
    /// where it crosses a line before.
    type Touch = (Vec<i32>, Option<(i32, i32)>);
    let touch: Vec<Touch> = line
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let p = at(v.node);
            let way = line.get(i + 1).map(|u| at(u.node) - p);
            let mut faces = Vec::new();
            let mut across = None;
            for e in &before.edges {
                for w in e.vertices.windows(2) {
                    let (s, q) = (before.nodes[w[0].node as usize - 1].0, before.nodes[w[1].node as usize - 1].0);
                    let d = q - s;
                    let len2 = d.x * d.x + d.y * d.y;
                    if len2 == 0.0 {
                        continue;
                    }
                    let t = ((p.x - s.x) * d.x + (p.y - s.y) * d.y) / len2;
                    let off = (p.x - s.x) * d.y - (p.y - s.y) * d.x;
                    if t < -1e-9 || t > 1.0 + 1e-9 || off.abs() > 1e-6 * len2.sqrt() {
                        continue;
                    }
                    faces.extend([w[0].faces.0, w[0].faces.1]);
                    if t > 1e-9 && t < 1.0 - 1e-9 && across.is_none() {
                        // (face entered, face left) going along the line.
                        across = way.map(|g| if d.x * g.y - d.y * g.x > 0.0 { w[0].faces } else { (w[0].faces.1, w[0].faces.0) });
                    }
                }
            }
            (faces, across)
        })
        .collect();
    let face_after = |i: usize| touch[i].1.map(|f| f.0).or_else(|| touch[i + 1..].iter().find_map(|t| t.1.map(|f| f.1)));
    let mut order = Vec::new();
    let mut pieces = vec![(0, line.len().saturating_sub(1))];
    while let Some((lo, hi)) = pieces.pop() {
        if hi <= lo + 1 {
            continue;
        }
        let face = face_after(lo);
        let on: Vec<usize> = (lo + 1..hi).filter(|i| face.is_some_and(|f| touch[*i].0.contains(&f))).collect();
        let inner: Vec<usize> = if on.is_empty() { (lo + 1..hi).collect() } else { on };
        let lowest = |i: &usize| (at(line[*i].node).x, at(line[*i].node).y);
        let Some(best) = inner.into_iter().min_by(|x, y| lowest(x).partial_cmp(&lowest(y)).unwrap_or(std::cmp::Ordering::Equal)) else { continue };
        let node = line[best].node as usize - 1;
        if new.contains(&node) && !order.contains(&node) {
            order.push(node);
        }
        pieces.push((best, hi));
        pieces.push((lo, best));
    }
    let rest: Vec<usize> = new.iter().copied().filter(|i| !order.contains(i)).collect();
    order.extend(rest);
    order
}

/// The arrangement of `members` with the last one, being drawn, cut to its
/// first `j` points (closed or not).
fn drawn_state(members: &[Member], outside: i32, j: usize, closed: bool) -> Result<Arrangement, DxfError> {
    let k = members.len() - 1;
    let mut prefix = members[k].clone();
    prefix.path.truncate(j);
    prefix.elevations.truncate(j);
    prefix.elevation_points.truncate(j);
    prefix.closed = closed;
    if let Some(last) = prefix.path.last_mut().filter(|_| !closed) {
        last.1 = None;
    }
    let mut all = members[..k].to_vec();
    all.push(prefix);
    arrangement_of(&all, outside)
}

/// The times DRAWFEATURELINE puts the line on the site once its point `j`
/// (from 2) is placed (see [`drawn_numbering`]).
fn drawn_times(line: &Member, j: usize) -> usize {
    (if j == 2 { 3 } else { 2 }) + (line.elevations[j - 2] == 0.0) as usize
}

/// How a member came to meet the others, for the marks the application
/// leaves (measured in the template's `Site` over two crossed lines):
/// - `Created`: a feature line made from a 3D polyline by the object
///   model: every split edge, the new one's too, takes 0x80;
/// - `Drawn`: DRAWFEATURELINE: the new line keeps 0x10030, the lines it
///   splits take 0x80 and their new crossing points 0x40, and its node
///   and face ids skip those of the line's earlier states (see
///   [`drawn_numbering`]);
/// - `FromObjects`: Create Feature Lines from objects: as `Created`, the
///   crossed lines' new crossing points 0x40 too;
/// - `Moved`: an edit of a line's points in plan (moved, a PI inserted
///   or deleted): the line keeps its edge flags, the lines it now splits
///   take 0x80, no point 0x40;
/// - `Reelevated`: an edit of its elevations alone: the line joins again
///   as the newest member (its 0x80 cleared, 0x80 on its first point off
///   the others, its crossings new nodes, the crossed lines' points there
///   0x40).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Marks {
    #[default]
    Created,
    Drawn,
    FromObjects,
    Moved,
    Reelevated,
}

impl NextIds {
    /// The face ids an arrangement replays, as the record numbers them.
    fn number_faces(&self, a: &mut Arrangement) {
        if self.face_map.is_empty() && self.drawn.is_none() {
            return;
        }
        let skip = self.drawn.as_ref().map_or(0, |d| d.face_skip);
        let real = |id: i32| match self.face_map.iter().find(|(s, _)| *s == id) {
            Some(&(_, r)) => r,
            None if id >= self.face_next.0 => self.face_next.1 + skip + id - self.face_next.0,
            None => id,
        };
        for id in &mut a.face_ids {
            *id = real(*id);
        }
        // A line ended on another's point: putting that line on the site
        // again last renews the ids of the faces it splits that the drawn
        // line's last put made (measured: 49 to 50 beside the met line).
        if let Some(d) = self.drawn.as_ref().filter(|d| d.met.is_some_and(|m| m.1)) {
            let (o, _) = d.met.unwrap_or_default();
            let fresh = self.face_next.1 + d.face_skip;
            let mut renewed = self.face_next.1 + d.met_faces;
            let mut sides: Vec<i32> = a.edges.get(o).map(|e| e.vertices.iter().flat_map(|v| [v.faces.0, v.faces.1]).collect()).unwrap_or_default();
            sides.dedup();
            for f in sides.into_iter().filter(|f| *f >= 1) {
                let Some(id) = a.face_ids.get_mut(f as usize - 1) else { continue };
                if *id >= fresh && *id < self.face_next.1 + d.met_faces && renewed < self.face_next.1 + d.faces {
                    *id = renewed;
                    renewed += 1;
                }
            }
        }
        a.next_face = match &self.drawn {
            Some(d) => self.face_next.1 + d.faces,
            None => real(a.next_face),
        };
    }
}

/// The edge ids of `count` members: those the container gave its members,
/// then the next free ones.
fn member_edge_ids(next: &NextIds, count: usize) -> Vec<i32> {
    let mut ids: Vec<i32> = next.edge_ids.iter().copied().take(count).collect();
    let mut free = next.next_edge.max(ids.iter().max().map_or(1, |m| m + 1));
    while ids.len() < count {
        ids.push(free);
        free += 1;
    }
    ids
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum MemberKind {
    Alignment,
    FeatureLine,
    /// A parcel segment; a closed one joins its last point to the first.
    LotLine { closed: bool },
    /// A profile of an alignment on the site: an edge without points
    /// (WC64, WC65).
    Profile,
}

impl Member {
    fn closed(&self) -> bool {
        self.closed || self.kind == MemberKind::LotLine { closed: true }
    }

    /// The path the member takes, closed back to its first point for a
    /// closed lot line.
    fn outline(&self) -> Vec<PathPoint> {
        if self.path.is_empty() {
            return self.read.as_ref().map(|r| r.shape.clone()).unwrap_or_default();
        }
        let mut path = self.path.clone();
        if self.closed() {
            path.extend(self.path.first().map(|p| (p.0, None)));
        }
        path
    }
}

/// The bucket of a key in the application's hash order for a table of
/// `count` entries (the container's node records and elevation points,
/// each bucket in key order): linear hashing from eight buckets, one more
/// bucket split off while the table holds more than eight entries a
/// bucket; with `level` the power of two at most the bucket count and
/// `split` the buckets past it, a key goes to `key mod level`, or
/// `key mod 2 level` below `split` (WF27: 9 points in 8 buckets; WF28: 130
/// elevation points and 132 nodes in 17 buckets, 32 64 96 128 first and
/// 16 48 80 112 last).
fn hash_order(count: usize) -> impl Fn(i32) -> i32 {
    hash_order_of(hash_buckets(count))
}

/// The buckets of a table holding `count` entries.
fn hash_buckets(count: usize) -> usize {
    let mut buckets = 8;
    while count > 8 * buckets {
        buckets += 1;
    }
    buckets
}

/// The buckets of the table that lists `ids` in this order: a table keeps
/// the size it grew to (measured: gradings erased from a site, its nodes
/// listed in the buckets of the table before).
fn read_buckets(ids: &[i32]) -> usize {
    let base = hash_buckets(ids.len());
    (base..base + 64)
        .find(|b| {
            let bucket = hash_order_of(*b);
            ids.windows(2).all(|w| bucket(w[0]) <= bucket(w[1]))
        })
        .unwrap_or(base)
}

/// The order of a table of `buckets` buckets.
fn hash_order_of(buckets: usize) -> impl Fn(i32) -> i32 {
    let level = 1 << buckets.ilog2();
    let split = (buckets - level) as i32;
    let level = level as i32;
    move |key| {
        let b = key.rem_euclid(level);
        if b < split { key.rem_euclid(2 * level) } else { b }
    }
}

/// Edge flags of an alignment and of a feature line in a container.
const ALIGNMENT_EDGE: i32 = 0x30;
const FEATURE_LINE_EDGE: i32 = 0x1_0030;
/// Edge flags of a parcel segment; bit 1 marks a closed one.
const LOT_LINE_EDGE: i32 = 0x30;
/// Edge flag of an edge another member's crossing added a node to.
const CROSSED_EDGE: i32 = 0x80;
/// Point flag of a point on a node an earlier member made (WP08).
const SHARED_NODE: i32 = 0x80_0000;
/// The edge flag and point flags a container read keeps (see
/// [`ReadEdge`]).
const READ_EDGE: i32 = 0x800;
const READ_POINT: i32 = 0x30;

/// The site's container (`AECC_FEATURE_STYLE` owned by the site): the
/// topology of its members, each an edge through its own nodes, and the
/// faces closed lot lines make.
///
/// ```text
/// BS 0x04BE, BL 0, BL 0 (no children), BL 0, BL 32, 7 bits 0111010,
/// elevation points: BL next free key, BL k, k x {BL key, BL 21, BD the
///   point's index in its feature line, 17 bits 10000000000101010,
///   BL key, BL 0, BL 0, BD elevation, B 0, BL 0} (in [`hash_order`];
///   written anew, keys 1..k in edge order), BL 1, BL 0,
/// BL 0x80000001,
/// nodes: BL next free id, BL n, BL first id, n x {3BD (z the
///   elevation), 3 bits 010, BL next id} (written anew, ids per member:
///   its ends, then its inner points, a closed one's in path order; the
///   records in [`hash_order`], WP15 and WP16 with 30 and 50 nodes in
///   eight buckets)
/// A container read keeps its node ids, elevation point keys and next
/// free ones (the application does not reuse those of removed points:
/// WF22, WF25, WF26); new points take the next free ones.
/// edges: BL next free id, BL m slots, per member BL 0, BL id (1..m),
///   BL flags (0x30 alignment, 0x10030 feature line, 0x31 closed lot
///   line), BL count, BL 0,
///   count x {BL kind (0 line, 1 arc, 2 last),
///   BL flags, BL node, BL left face, BL right face (0, 0 on the last
///   point), an arc: BD bulge, BL 0}, BL j, the keys of the
///   edge's j elevation points in order, BL 0 x 3 (a closed edge has no
///   last point: its last one starts the segment back to the first)
/// faces: BL next free id, BL count (0 without members), per face {BL id,
///   BL id, BL flags, BL loops, per loop {BL entry node, BL entry index}}
///   (see [`super::arrangement`])
/// BL 1, BL 1, BL p + 1 (p parcels), 10 x BL 1, BL p, BL 1 .. p,
///   5 x BL 0
/// references: hard pointer 0 per elevation point, per member its record
///   (soft pointer) and soft pointer 0, then (with members) the site and
///   soft pointer 0, per parcel its record and soft pointer 0, then the
///   default feature line style (hard)
/// texts: ""
/// ```
///
/// The points run as one chain through the members in edge order: a
/// point's flags are 2 (0x400400 for an elevation point), with 0x10 added
/// when another segment follows it (in its edge or a later one) and 0x20
/// when that is so or its edge is closed, 0x80 on the first point of an
/// edge after the first, 0x010F0000 for an arc; an open edge's last
/// point's are 10 (WT07, WT10 to WT13, WF01 to WF06; written for their
/// members, the containers equal the samples' bit for bit).
///
/// Members that meet (lot lines, feature lines) are split where they meet: the
/// nodes another member's crossing adds to an edge have flags 0x400
/// instead of 2 and mark the edge with 0x80; a point on an earlier node
/// carries 0x800000, and 0x80 on a first point only marks an edge that
/// starts off every earlier line. The faces, their entries and flags are
/// those [`build`] gives (WP03 to WP20: written for their segments the
/// containers equal the samples' but for the newest member's point flags
/// 0x10 and 0x20 once it meets another). Edge flag 0x800 marks the feature
/// lines a drawing was opened with once another member joins (see
/// `CadDocument::civil_session_edges`).
///
/// The members with points as the arrangement takes them.
fn member_inputs(members: &[Member]) -> Vec<Input<'_>> {
    members
        .iter()
        .filter(|m| !m.path.is_empty())
        .map(|m| Input { path: &m.path, elevations: &m.elevations, closed: m.closed(), feature_line: m.kind == MemberKind::FeatureLine, lot_line: matches!(m.kind, MemberKind::LotLine { .. }) })
        .collect()
}

/// The loops of face `face` (number) as its half-edges in order.
fn face_cycles(a: &Arrangement, face: i32) -> Vec<Vec<(i32, i32)>> {
    let mut loops: Vec<Vec<(i32, i32)>> = Vec::new();
    for (h, _) in a.halves.iter().filter(|h| h.1 == face) {
        match loops.last_mut() {
            Some(l) if l.last().is_some_and(|p| p.1 == h.0) => l.push(*h),
            _ => loops.push(vec![*h]),
        }
    }
    loops
}

/// The entries of the faces an opened drawing's first new line (edge `k`)
/// meets, as the application gives them: a face the line splits gives
/// the part holding the half-edge after its entry the line's segment, the
/// other parts, and a face the line only reaches into, the first half-edge
/// the line left whole after the line round the face (measured: a
/// rectangle split across and along, and through its corner, and a loose
/// end in the face above). A line from objects goes by the old entry's
/// half-edge instead (see the comment where it is named).
fn reopened_entries(arrangement: &mut Arrangement, old: &Arrangement, k: usize, objects: bool, reput: Option<bool>, held: &[i32]) {
    let a: &Arrangement = arrangement;
    let mut updates: Vec<(usize, Vec<(i32, i32)>)> = Vec::new();
    let at = |x: &Arrangement, n: i32| x.nodes[n as usize - 1].0;
    let near = |p: Vector2, q: Vector2| (p - q).length() < 1e-9 * (1.0 + p.x.abs().max(p.y.abs()));
    let line: Vec<i32> = a.edges[k].vertices.iter().map(|v| v.node).collect();
    let on_line = |h: (i32, i32)| line.windows(2).any(|w| (w[0], w[1]) == h || (w[1], w[0]) == h);
    let whole = |h: (i32, i32)| old.halves.iter().any(|(o, _)| near(at(old, o.0), at(a, h.0)) && near(at(old, o.1), at(a, h.1)));
    let entry = |a: &Arrangement, h: (i32, i32)| (h.0, a.outgoing[h.0 as usize - 1].iter().position(|t| *t == h.1).unwrap_or(0) as i32);
    // The parts the line touches, by the old face they lie in.
    let mut parts: Vec<(i32, i32)> = Vec::new();
    let mut closes_outside = false;
    for f in 2..=a.faces.len() as i32 {
        if face_cycles(a, f).iter().flatten().any(|h| on_line(*h)) {
            match old.face_at(a.faces[f as usize - 1].label, 0) {
                Some(o) if o >= 2 => parts.push((f, o)),
                _ => closes_outside = true,
            }
        }
    }
    // A line closing a region off the outside through a node of another
    // line names every face it bounds by its own half-edge, the furthest
    // along it (measured: a line across a region and on over another
    // line's point, drawn either way; a line closing one by crossings
    // alone leaves the faces as above)...
    // ... but a drawn line only from or to another's point, not over one,
    // and the met line put again before the drawn line's last puts, go by
    // the parts as below (measured: lines from and to a line's loose end
    // closing a region off the outside and cutting a face's corner).
    let inner = if reput != Some(true) { &line[1..line.len().saturating_sub(1).max(1)] } else { &line[..] };
    let over_node = inner.iter().any(|n| old.nodes.iter().any(|o| near(o.0, at(a, *n))));
    if closes_outside && over_node {
        let along = |h: (i32, i32)| line.windows(2).position(|w| (w[0], w[1]) == h || (w[1], w[0]) == h);
        // ... but for a face it splits across the old entry's half-edge:
        // its parts are named as below (measured: a rectangle split along
        // past the entry, by the furthest half-edge; split across its
        // entry, as a split face).
        let cut = |o: i32| {
            old.faces[o as usize - 1].entries.first().and_then(|&(node, j)| Some((at(old, node), at(old, *old.outgoing[node as usize - 1].get(j as usize)?)))).is_some_and(|(p, q)| !a.halves.iter().any(|(h, _)| near(at(a, h.0), p) && near(at(a, h.1), q)))
        };
        let skip: Vec<i32> = parts.iter().filter(|p| parts.iter().filter(|q| q.1 == p.1).count() > 1 && cut(p.1)).map(|p| p.0).collect();
        for f in (2..=a.faces.len() as i32).filter(|f| !skip.contains(f)) {
            let mut entries = a.faces[f as usize - 1].entries.clone();
            for round in face_cycles(a, f) {
                let Some(h) = round.iter().copied().filter(|h| along(*h).is_some()).max_by_key(|h| along(*h)) else { continue };
                if let Some(e) = entries.iter_mut().find(|e| round.iter().any(|x| *x == (e.0, *a.outgoing[e.0 as usize - 1].get(e.1 as usize).unwrap_or(&0)))) {
                    *e = entry(a, h);
                }
            }
            updates.push((f as usize - 1, entries));
        }
        parts.retain(|p| skip.contains(&p.0));
    }
    for &(f, o) in &parts {
        let split = parts.iter().filter(|p| p.1 == o).count() > 1;
        // The part keeping the face's id (see `split_keepers`): the one at
        // the face's westmost corner where lines meet or end.
        let corner = face_nodes(old, o).into_iter().filter(|n| old.degree.get(*n as usize - 1).is_some_and(|x| *x != 2)).map(|n| at(old, n)).min_by(|p, q| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y)));
        let holds = |g: i32| corner.is_some_and(|c| face_nodes(a, g).into_iter().any(|n| near(at(a, n), c)));
        let id_keeper = match parts.iter().filter(|p| p.1 == o && holds(p.0)).count() {
            1 => holds(f),
            _ => a.face_id(f) == old.face_id(o),
        };
        let mut entries = a.faces[f as usize - 1].entries.clone();
        for round in face_cycles(a, f) {
            let Some(last) = (0..round.len()).find(|i| on_line(round[*i]) && !on_line(round[(i + 1) % round.len()])) else { continue };
            let after = || (1..=round.len()).map(|s| round[(last + s) % round.len()]).find(|h| whole(*h));
            // A line from objects: the part keeping the face's number
            // keeps the old entry's half-edge while it is whole round it,
            // and with only the entry's far piece takes the first whole
            // half-edge after the line; the others take the line's own. A
            // face it only reaches into keeps its entry, but where the line
            // joins two of its loops, the loop takes the last of the line's
            // half-edges from the entry (measured: lines from objects across
            // faces from the outside, both ways, across a corner, and
            // closing two faces off one).
            let old_entry = old.faces[o as usize - 1].entries.first().and_then(|&(node, j)| Some((at(old, node), at(old, *old.outgoing[node as usize - 1].get(j as usize)?))));
            let same = |h: &(i32, i32), (p, q): (Vector2, Vector2)| near(at(a, h.0), p) && near(at(a, h.1), q);
            let intact = old_entry.and_then(|e| round.iter().copied().find(|h| same(h, e)));
            let piece = old_entry.and_then(|(p, q)| {
                let d = q - p;
                round.iter().copied().find(|h| {
                    let e = at(a, h.1) - at(a, h.0);
                    near(at(a, h.0), p) && (d.x * e.y - d.y * e.x).abs() <= 1e-9 * d.length() * e.length() && d.x * e.x + d.y * e.y > 0.0
                })
            });
            let lowest = parts.iter().filter(|p| p.1 == o).all(|p| a.face_id(p.0) >= a.face_id(f));
            let tail = old_entry.and_then(|(p, q)| {
                let d = q - p;
                round.iter().copied().find(|h| {
                    let e = at(a, h.1) - at(a, h.0);
                    near(at(a, h.1), q) && !near(at(a, h.0), p) && (d.x * e.y - d.y * e.x).abs() <= 1e-9 * d.length() * e.length() && d.x * e.x + d.y * e.y > 0.0
                })
            });
            // A line put on the site again (see [`drawn_numbering`]): the
            // part keeping the face's id takes the half-edge just after the
            // line where it is whole, the others (and it, else) the first
            // of the line's half-edges that no other line runs along and
            // that bounds the part on one side only (measured: lines drawn
            // to a line's inner point and end and along its last segment).
            let own = |h: &(i32, i32)| on_line(*h) && !round.contains(&(h.1, h.0)) && !a.edges.iter().enumerate().any(|(e, edge)| e != k && edge.vertices.windows(2).any(|w| (w[0].node, w[1].node) == *h || (w[1].node, w[0].node) == *h));
            let h = if let Some(at_end) = reput {
                // ... put before the drawn line's last puts, it names only
                // the part keeping the face's id (measured: lines drawn
                // from a line's end and inner point).
                if !at_end && !(split && id_keeper) {
                    continue;
                }
                let next = round[(last + 1) % round.len()];
                if split && id_keeper && whole(next) { Some(next) } else { round.iter().copied().find(own) }
            } else if objects {
                if !split {
                    let joined = face_cycles(old, o).len() > face_cycles(a, f).len();
                    match intact.and_then(|e| round.iter().position(|h| *h == e)) {
                        Some(i) if joined => (i..i + round.len()).map(|s| round[s % round.len()]).rfind(|h| on_line(*h)),
                        Some(i) => Some(round[i]),
                        None => after(),
                    }
                } else if lowest && intact.is_some() {
                    intact
                } else if lowest && piece.is_none() && tail.is_some() {
                    // ... the half-edge after that piece where the part
                    // holds the face's object (see [`entry_end_holders`]),
                    // whole or not; else the line's own where no half-edge
                    // after it is whole (measured: lines from objects across
                    // a triangle, through its entry's half-edge, both ways).
                    if held.contains(&a.face_id(f)) {
                        tail.and_then(|t| round.iter().position(|h| *h == t)).map(|i| round[(i + 1) % round.len()])
                    } else {
                        after().or_else(|| round.iter().copied().find(|h| on_line(*h)))
                    }
                } else {
                    round.iter().copied().find(|h| on_line(*h))
                }
            } else if !split {
                after()
            } else if id_keeper && (intact.is_none() || parts.iter().all(|p| p.1 == o)) {
                // A drawn line: the part keeping the face's id takes the
                // first whole half-edge after the line where the old entry's
                // is not whole round it or the line splits no other face,
                // else, as the other parts, the line's own (measured:
                // rectangles split across, along and at a corner, a loop of
                // one line split both ways and cut at each corner, a face
                // split beside a group of lines joined to its side, a square's
                // corner away from its entry cut off; a line on across four
                // faces, the last kept whole round its entry).
                after().or_else(|| round.iter().copied().find(|h| on_line(*h)))
            } else {
                round.iter().copied().find(|h| on_line(*h))
            };
            let Some(h) = h else { continue };
            if let Some(e) = entries.iter_mut().find(|e| round.iter().any(|x| *x == (e.0, *a.outgoing[e.0 as usize - 1].get(e.1 as usize).unwrap_or(&0)))) {
                *e = entry(a, h);
            }
        }
        updates.push((f as usize - 1, entries));
    }
    for (i, entries) in updates {
        arrangement.faces[i].entries = entries;
    }
}

/// The ids read of the arrangement's nodes (0 for the others): the
/// members' points', and the crossings' the members hold.
fn read_node_ids(members: &[Member], a: &Arrangement) -> Vec<i32> {
    let mut ids = vec![0; a.nodes.len()];
    for (m, edge) in members.iter().zip(&a.edges) {
        for (i, v) in edge.vertices.iter().filter(|v| !v.inserted).enumerate() {
            if let Some(&(id, _)) = m.ids.get(i).filter(|x| x.0 > 0) {
                ids[v.node as usize - 1] = id;
            }
        }
        let Some(r) = &m.read else { continue };
        for v in edge.vertices.iter().filter(|v| v.inserted) {
            let p = a.nodes[v.node as usize - 1].0;
            if let Some(x) = r.inserted.iter().find(|(q, _, _)| same_solved_point(*q, p)) {
                ids[v.node as usize - 1] = x.1;
            }
        }
    }
    ids
}

/// The arrangement of `members`, with an empty edge for each member
/// without points (the outside face's `outside` flags without members
/// with points).
fn arrangement_of(members: &[Member], outside: i32) -> Result<Arrangement, DxfError> {
    arrangement_keeping(members, outside, &[], &[])
}

/// [`arrangement_of`], the last member's splits keeping faces' ids as
/// `keep` names (see [`build_keeping`]).
fn arrangement_keeping(members: &[Member], outside: i32, keep: &[(usize, Vector2)], read: &[(usize, Vec<(usize, usize)>)]) -> Result<Arrangement, DxfError> {
    let inputs = member_inputs(members);
    let mut arrangement = if inputs.is_empty() { super::arrangement::without_points(outside) } else { build_keeping(&inputs, keep, read).map_err(invalid)? };
    for (i, m) in members.iter().enumerate() {
        if m.path.is_empty() {
            arrangement.edges.insert(i, super::arrangement::Edge::without_points());
        }
    }
    Ok(arrangement)
}

/// The positions of the faces with these ids in the hash order a
/// container lists them in ([`hash_order`]), its table holding `slots`.
fn id_slot_order(ids: &[i32], slots: usize) -> Vec<usize> {
    let bucket = hash_order(slots);
    let mut order: Vec<usize> = (0..ids.len()).collect();
    order.sort_by_key(|i| (bucket(ids[*i]), ids[*i]));
    order
}

pub(super) fn write_container(doc: &mut CadDocument, handle: Handle, site: Handle, members: &[Member], parcels: &[u64], style: u64, next: NextIds) -> Result<Arrangement, DxfError> {
    // Members moved onto the site have no points (their edges are empty)
    // until the application builds the container again; the arrangement is
    // that of the others (WT04F: a feature line added to WT04).
    let arrangement = arrangement_keeping(members, next.outside, &next.face_keep, &next.face_read)?;
    write_container_arranged(doc, handle, site, members, parcels, style, next, arrangement)
}

/// [`write_container`] over a GIVEN arrangement — the drawn-rings form
/// (E-2): the rings' faces are carried side by side
/// (`arrangement::drawn_rings`), not re-derived from the members, which
/// would split every crossing into cells.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub(super) fn write_container_arranged(doc: &mut CadDocument, handle: Handle, site: Handle, members: &[Member], parcels: &[u64], style: u64, next: NextIds, mut arrangement: Arrangement) -> Result<Arrangement, DxfError> {
    next.number_faces(&mut arrangement);
    // A removed member's slot is kept where it was read only while the
    // members stay the ones read: an added or removed member would move
    // the slots by a rule not measured.
    if !next.vacant.is_empty() && members.len() != next.edge_ids.len() {
        return Err(invalid("the container keeps slots of removed members; adding or removing one is not written"));
    }
    // A graded site is written with its lines and faces as read (its
    // name, description, numbering): a change of its lines or parcels
    // rebuilds its gradings (measured: an elevation of the graded line
    // edited, its cut/fill turn moves along the line, the gradings' nodes
    // and faces take new ids and their elements are rewritten), which
    // this crate does not do.
    if let Some((_, _, read)) = &next.elements {
        let reelevated = matches!(next.marks, Marks::Reelevated);
        if (next.actor.is_some() && !reelevated) || members.len() != next.edge_ids.len() || members.iter().any(|m| m.read.is_none()) || parcels != read.as_slice() {
            return Err(invalid("the site is graded: a change of its lines or parcels rebuilds its gradings, which is not written"));
        }
    }
    // The first line added after a drawing with lines is opened, and a
    // line from objects also in the session that wrote the container
    // (measured: a line from objects across a face's corner after another
    // of the session, its entries as after the drawing is opened).
    if let Some(k) = next.actor.filter(|k| {
        matches!(next.marks, Marks::Drawn | Marks::FromObjects)
            && members.get(*k).is_some_and(|m| m.read.is_none())
            && members[..*k].iter().any(|m| m.read.is_some())
            && (!doc.civil_session_edges.iter().any(|(c, _)| *c == handle.value()) || next.marks == Marks::FromObjects)
    }) {
        // A line drawn from or to another's point puts that line on the
        // site again: before its own last puts, or after them when ended
        // on it (see [`drawn_numbering`]).
        let met = next.drawn.as_ref().and_then(|d| d.met);
        let reput = |arrangement: &mut Arrangement, o: usize, at_end: bool| {
            let others: Vec<Member> = members.iter().enumerate().filter(|(i, _)| *i != o).map(|(_, m)| m.clone()).collect();
            if let Ok(old) = arrangement_of(&others, next.outside) {
                reopened_entries(arrangement, &old, o, false, Some(at_end), &[]);
            }
        };
        if let Ok(mut old) = arrangement_of(&members[..k], next.outside) {
            // A line from objects goes by the faces' entries as read
            // (measured: lines from objects across a face whose arranged
            // entry differs from the one read, both ways).
            if next.marks == Marks::FromObjects {
                for (f, read) in &next.face_read {
                    if let Some(face) = old.faces.get_mut(*f) {
                        face.entries = read.iter().map(|&(n, k)| (n as i32 + 1, k as i32)).collect();
                    }
                }
            }
            reopened_entries(&mut arrangement, &old, k, next.marks == Marks::FromObjects, None, &next.split_kept);
        }
        if let Some((o, at_end)) = met {
            reput(&mut arrangement, o, at_end);
        }
    }
    // The ids of the arrangement's nodes and the keys of the members'
    // elevation points: those the container gave them, the rest the next
    // free ones in node and edge order (1.. when written anew).
    let mut node_ids = vec![0; arrangement.nodes.len()];
    let mut node_z: Vec<Option<f64>> = vec![None; arrangement.nodes.len()];
    let mut point_keys: Vec<Vec<i32>> = Vec::with_capacity(members.len());
    for (m, edge) in members.iter().zip(&arrangement.edges) {
        let own = edge.vertices.iter().filter(|v| !v.inserted);
        for (i, v) in own.enumerate() {
            let id = m.ids.get(i).map_or(0, |x| x.0);
            if id > 0 {
                node_ids[v.node as usize - 1] = id;
            }
        }
        // Nodes other members' crossings added keep the ids read, and the
        // elevations: the line put on the site last gave its own there
        // (measured: a line's elevations edited, the crossing takes them).
        for v in edge.vertices.iter().filter(|v| v.inserted) {
            let p = arrangement.nodes[v.node as usize - 1].0;
            let Some(r) = &m.read else { continue };
            if let Some(k) = r.inserted.iter().position(|(q, _, _)| same_solved_point(*q, p)) {
                node_ids[v.node as usize - 1] = r.inserted[k].1;
                if let Some(z) = r.inserted_z.get(k) {
                    node_z[v.node as usize - 1] = Some(*z);
                }
            }
        }
        point_keys.push((0..m.path.len()).map(|i| if m.elevation_points[i] { m.ids.get(i).map_or(0, |x| x.1) } else { 0 }).collect());
    }
    let mut next_node = next.node.max(node_ids.iter().max().map_or(1, |m| m + 1));
    for id in node_ids.iter_mut().filter(|id| **id == 0) {
        *id = next_node;
        next_node += 1;
    }
    // A drawn line's points and crossings take the ids its last state
    // took (see [`drawn_numbering`]).
    if let (Some(d), Some(k)) = (&next.drawn, next.actor) {
        let base = next.node.max(1);
        let mut own = 0;
        let mut crossings: Vec<(usize, usize)> = Vec::new();
        let mut done: Vec<usize> = Vec::new();
        for (at, v) in arrangement.edges[k].vertices.iter().enumerate() {
            let i = v.node as usize - 1;
            if v.inserted {
                if node_ids[i] >= base {
                    match crossings.iter_mut().find(|c| c.1 == i) {
                        Some(c) => c.0 = at,
                        None => crossings.push((at, i)),
                    }
                }
                continue;
            }
            if let Some(id) = d.own.get(own).filter(|_| node_ids[i] >= base && !done.contains(&i)) {
                node_ids[i] = base + id;
                done.push(i);
            }
            own += 1;
        }
        // A crossing is found where the line reaches it the last time. The
        // crossings go by the segment of the line finding them, in its
        // order; a line starting outside first takes one of its crossings
        // on the outside (measured: lines from the outside across one to
        // five lines and on out, each way, and closing regions off the
        // outside). A segment's crossings turn over for each put of the
        // line at a segment starting at elevation 0 from that one on but
        // the first (measured: two to five crossings, lines from the
        // outside both ways and from inside a face, crossed by a line's
        // first or second segment, at elevation 0 and 10; segments split
        // before by other lines).
        crossings.sort_unstable();
        let line = &arrangement.edges[k].vertices;
        let segment = |at: usize| line[..at].iter().filter(|v| !v.inserted).count().saturating_sub(1);
        let outside = line.first().is_some_and(|v| v.faces == (1, 1));
        let mine: Vec<usize> = crossings.iter().map(|c| c.1).collect();
        let split = |i: usize| split_key(&arrangement, k, &mine, &node_ids, i);
        let outer = |i: usize| arrangement.halves.iter().any(|h| h.0 .0 == i as i32 + 1 && h.1 == 1);
        let elevations = &members[k].elevations;
        let mut grouped: Vec<(usize, usize)> = Vec::new();
        let mut c = 0;
        while c < crossings.len() {
            let s = segment(crossings[c].0);
            let mut group: Vec<(usize, usize)> = crossings[c..].iter().take_while(|x| segment(x.0) == s).copied().collect();
            c += group.len();
            // A line drawn from or to another's point finds its crossings
            // by the lines they cross, in their order (measured: lines from
            // and to lines' loose ends across two and three lines, closing
            // regions off the outside, each way).
            if d.met.is_some() {
                let crossed = |x: &(usize, usize)| arrangement.edges.iter().enumerate().position(|(o, e)| o != k && e.vertices.iter().any(|v| v.node as usize - 1 == x.1)).unwrap_or(usize::MAX);
                group.sort_by_key(crossed);
            }
            // Where the line closes a region off the outside past its first
            // crossing there, the crossing on the outside splitting the
            // segment of another line starting at the lowest id goes first;
            // else the one whose split segment ends lowest in plan (by x,
            // then y) on the side of the face part the line makes new;
            // but where the line meets a node on the outside's side on the
            // way, the crossing next to it (measured: a line through a loose
            // end and four lines, each way; lines across a loop of a line
            // cutting each of its corners off, and across a square cutting
            // two of its corners off and through two sides, each way).
            let closes = group.iter().find(|x| outer(x.1)).is_some_and(|x| line.get(x.0).is_some_and(|v| (v.faces.0 == 1) != (v.faces.1 == 1)));
            // A crossing's split segment: the ends it reaches on the side of
            // the face part the line makes new (the part without the face's
            // westmost corner) and on the other, and the line it is of; a
            // segment with the outside on both sides is taken at the
            // crossing itself.
            let corner = |x: &(usize, usize)| -> (Vector2, Vector2, usize) {
                let at_node = |n: i32| arrangement.nodes[n as usize - 1].0;
                let westmost = |f: i32| arrangement.halves.iter().filter(|h| h.1 == f).map(|h| at_node(h.0 .0)).min_by(|p, q| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y)));
                let bounded = |f: (i32, i32)| if f.0 == 1 { f.1 } else { f.0 };
                let p = arrangement.nodes[x.1].0;
                arrangement
                    .edges
                    .iter()
                    .enumerate()
                    .filter(|(o, _)| *o != k)
                    .find_map(|(o, e)| {
                        let at = e.vertices.iter().position(|v| v.node as usize - 1 == x.1)?;
                        let before = bounded(e.vertices[at.checked_sub(1)?].faces);
                        let after = bounded(e.vertices.get(at + 1).map(|_| e.vertices[at].faces)?);
                        if before == after || before == 1 || after == 1 {
                            return None;
                        }
                        let (b, a) = (westmost(before)?, westmost(after)?);
                        let other = |v: &&super::arrangement::Vertex| !mine.contains(&(v.node as usize - 1));
                        let ahead = e.vertices[at + 1..].iter().find(other).map(|v| at_node(v.node))?;
                        let back = e.vertices[..at].iter().rev().find(other).map(|v| at_node(v.node))?;
                        Some(if a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)).is_gt() { (ahead, back, o) } else { (back, ahead, o) })
                    })
                    .unwrap_or((p, p, usize::MAX))
            };
            let plan = |p: Vector2, q: Vector2| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y));
            // Of two ending at one corner (a corner cut off), the first along
            // the line where both split one line, else the one whose other
            // end is lower.
            let by_corner = |x: &(usize, usize), y: &(usize, usize)| {
                let (c, d) = (corner(x), corner(y));
                plan(c.0, d.0).then(if c.2 == d.2 { std::cmp::Ordering::Equal } else { plan(c.1, d.1) })
            };
            let touch = (0..line.len()).find(|j| line[*j].inserted && segment(*j) == s && !mine.contains(&(line[*j].node as usize - 1)) && outer(line[*j].node as usize - 1));
            let first = if let Some(t) = touch {
                group.iter().copied().min_by_key(|x| x.0.abs_diff(t))
            } else if closes {
                group.iter().copied().filter(|x| outer(x.1)).min_by_key(|x| split(x.1))
            } else {
                group.iter().copied().filter(|x| outer(x.1)).min_by(|x, y| by_corner(x, y))
            };
            if outside {
                if let Some(first) = first {
                    group.retain(|x| *x != first);
                    group.insert(0, first);
                }
            }
            if elevations.iter().skip(s).take(elevations.len().saturating_sub(s + 1)).filter(|z| **z == 0.0).count() % 2 == 0 {
                group.reverse();
            }
            grouped.extend(group);
        }
        let crossings = grouped;
        for (c, (_, i)) in crossings.iter().enumerate() {
            node_ids[*i] = base + d.crossings + c as i32;
        }
        // The met line's crossings take the ids its last put gave them.
        if let Some((o, _)) = d.met {
            for (c, i) in crossings_on(&arrangement, o).into_iter().enumerate() {
                node_ids[i] = base + d.met_crossings + c as i32;
            }
        }
        next_node = base + d.nodes;
    }
    // A line from objects added in a session that wrote the container
    // numbers its new crossings by the segments of the other lines they
    // split (measured: lines from objects across two lines one after
    // another); added to a drawing opened, or across a line the session
    // put on the site after opening it (measured: lines across lines from
    // objects of the session, each way), by the pieces they split it into
    // (see [`piece_order`]).
    if let Some(k) = next.actor.filter(|_| next.marks == Marks::FromObjects) {
        let base = next.node.max(1);
        let mut new: Vec<usize> = Vec::new();
        for v in arrangement.edges[k].vertices.iter().filter(|v| v.inserted) {
            let i = v.node as usize - 1;
            if node_ids[i] >= base && !new.contains(&i) {
                new.push(i);
            }
        }
        let mut ids: Vec<i32> = new.iter().map(|i| node_ids[*i]).collect();
        ids.sort_unstable();
        // The lines the session put on the site after the drawing was
        // opened the new line crosses.
        let ids_now = member_edge_ids(&next, members.len());
        let session = |o: usize| doc.civil_session_edges.contains(&(handle.value(), ids_now[o]));
        let opened = (0..members.len()).any(|o| o != k && members[o].read.is_some() && !session(o));
        let crosses_session = opened && arrangement.edges.iter().enumerate().any(|(o, e)| o != k && session(o) && e.vertices.iter().any(|v| new.contains(&(v.node as usize - 1))));
        if doc.civil_session_edges.iter().any(|(c, _)| *c == handle.value()) && !crosses_session {
            let mine = new.clone();
            new.sort_by_key(|i| split_key(&arrangement, k, &mine, &node_ids, *i));
        } else if let Ok(before) = arrangement_of(&members[..k], next.outside) {
            new = piece_order(&arrangement, &before, k, &new);
        }
        for (i, id) in new.iter().zip(ids) {
            node_ids[*i] = id;
        }
    }
    // A feature line joining the site across lot lines makes the
    // application number every node where a feature line meets a lot line
    // again, in the lot lines' point order, after the ids the new line's
    // crossings took (PD01: crossings 7, 8 then (100, 25) 9, (0, 25) 10;
    // PD03, PD05, PD09; PD08: a second line, the first line's crossings too,
    // 16 to 19, the crossing of the two lines keeping 15; F03: the line's own
    // points on the lot line keep theirs).
    // A new feature line's marks on the lot lines (PD01 to PD09, F01 to
    // F04): every lot line edge takes 0x800, its crossings by feature
    // lines no 0x80; a lot line the line meets marks its first point 0x80
    // and the nodes feature lines put on it 0x800000; one whose face the
    // line splits marks all its points 0x800 too.
    let new_line = members.last().filter(|m| m.kind == MemberKind::FeatureLine && m.ids.is_empty()).map(|_| members.len() - 1);
    let on_feature_lines: Vec<i32> = members.iter().zip(&arrangement.edges).filter(|(m, _)| m.kind == MemberKind::FeatureLine).flat_map(|(_, e)| e.vertices.iter().map(|v| v.node)).collect();
    let splits = new_line.is_some_and(|k| arrangement_of(&members[..k], next.outside).is_ok_and(|before| before.faces.len() < arrangement.faces.len()));
    let met_by_new: Vec<bool> = arrangement.edges.iter().map(|e| new_line.is_some_and(|k| e.vertices.iter().any(|v| arrangement.edges[k].vertices.iter().any(|w| w.node == v.node)))).collect();
    if let Some((k, _)) = members.iter().enumerate().next_back().filter(|(_, m)| m.kind == MemberKind::FeatureLine && m.ids.is_empty()) {
        let on_feature_lines: Vec<i32> = members.iter().zip(&arrangement.edges).filter(|(m, _)| m.kind == MemberKind::FeatureLine).flat_map(|(_, e)| e.vertices.iter().filter(|v| v.inserted).map(|v| v.node)).collect();
        let lot_lines: Vec<&super::arrangement::Edge> = members.iter().zip(&arrangement.edges).filter(|(m, _)| matches!(m.kind, MemberKind::LotLine { .. })).map(|(_, e)| e).collect();
        let new_line = &arrangement.edges[k];
        if lot_lines.iter().any(|e| e.vertices.iter().any(|v| v.inserted && new_line.vertices.iter().any(|w| w.node == v.node))) {
            let mut done: Vec<i32> = Vec::new();
            for v in lot_lines.iter().flat_map(|e| &e.vertices).filter(|v| v.inserted && on_feature_lines.contains(&v.node)) {
                if !done.contains(&v.node) {
                    done.push(v.node);
                    node_ids[v.node as usize - 1] = next_node;
                    next_node += 1;
                }
            }
        }
    }
    let mut next_key = next.key.max(point_keys.iter().flatten().max().map_or(1, |m| m + 1));
    for (m, keys) in members.iter().zip(&mut point_keys) {
        for (key, _) in keys.iter_mut().zip(&m.elevation_points).filter(|(k, e)| **k == 0 && **e) {
            *key = next_key;
            next_key += 1;
        }
    }
    let id_of = |node: i32| if node > 0 { node_ids[node as usize - 1] } else { node };
    let elevation_points = members.iter().map(|m| m.elevation_points.iter().filter(|x| **x).count()).sum::<usize>();
    let edge_ids = member_edge_ids(&next, members.len());
    // The table's entries each keep a reference, the elevation points'
    // and the attached lot lines' alike; each attached line's record two
    // to the container (measured: SL2's one line `(0, 5), (C, 4), (C, 4)`
    // before the members, FF1's two `(0, 5) x 2, (C, 4) x 4`).
    let attached_count = next.attachments.iter().filter(|a| edge_ids.contains(&a.edge)).count();
    let mut refs: Vec<Ref> = vec![hard_pointer(0); elevation_points + attached_count];
    refs.extend((0..2 * attached_count).map(|_| soft_pointer(handle.value())));
    if let Some((_, carried, _)) = &next.elements {
        refs.extend(carried.iter().copied());
    }
    // The table keeps the size it grew to: the removed members' slots
    // count (measured: gradings erased from a site, its members listed
    // in the buckets of the table before).
    let edge_slots = {
        let bucket = hash_order(edge_ids.len() + next.vacant.len());
        let rank = |id: i32| next.edge_listed.iter().position(|x| *x == id).unwrap_or(usize::MAX);
        let mut order: Vec<usize> = (0..edge_ids.len()).collect();
        order.sort_by_key(|i| (bucket(edge_ids[*i]), rank(edge_ids[*i]), edge_ids[*i]));
        order
    };
    let face_slots = {
        let bucket = hash_order(arrangement.face_ids.len());
        let ids = &arrangement.face_ids;
        let rank = |id: i32| next.face_rank.iter().position(|f| *f == id).unwrap_or(usize::MAX);
        let mut order: Vec<usize> = (0..ids.len()).collect();
        order.sort_by_key(|i| (bucket(ids[*i]), rank(ids[*i]), ids[*i]));
        order
    };
    refs.extend(edge_slots.iter().flat_map(|e| [soft_pointer(members[*e].handle), soft_pointer(0)]));
    // The site is listed with the outside face, the parcels with theirs
    // (no faces once the application has opened a container of members
    // without points again: WT04R), and a face's grading after it.
    refs.extend(face_slots.iter().flat_map(|f| {
        let grading = next.gradings.iter().find(|g| Some(&g.0) == arrangement.face_ids.get(*f)).map_or(0, |g| g.1);
        let site = if next.companion.is_some() { 0 } else { site.value() };
        [soft_pointer(if *f == 0 { site } else { parcels.get(*f - 1).copied().unwrap_or(0) }), soft_pointer(grading)]
    }));
    if next.companion.is_none() {
        refs.extend(next.styles.iter().copied());
        if !next.unstyled {
            refs.push(hard_pointer(style));
        }
    }
    let tag = next.companion.as_ref().map_or(next.head, |c| c.0 as i32);
    let strings = match &next.companion {
        Some((_, label)) => vec![label.clone(), String::new()],
        None => vec![String::new()],
    };
    // A member joining the site marks the feature lines the drawing was
    // opened with 0x800, their last points 2 for 10 (measured: lines
    // drawn in a drawing opened from a file, the lines drawn before in
    // the same session keep theirs).
    let joining = members.iter().any(|m| m.read.is_none()) && members.iter().any(|m| m.read.is_some());
    let opened: Vec<bool> = members
        .iter()
        .zip(&edge_ids)
        .map(|(m, id)| joining && m.kind == MemberKind::FeatureLine && m.read.as_ref().is_some_and(|r| r.flags & READ_EDGE == 0) && !doc.civil_session_edges.contains(&(handle.value(), *id)))
        .collect();
    // The feature lines the drawing was opened with, those an earlier
    // opening marked 0x800 as well: their crossing marks keep as read
    // (measured: lines from objects added one after another, each in the
    // drawing the last was saved to).
    let from_file: Vec<bool> = members
        .iter()
        .zip(&edge_ids)
        .map(|(m, id)| joining && m.kind == MemberKind::FeatureLine && m.read.is_some() && !doc.civil_session_edges.contains(&(handle.value(), *id)))
        .collect();
    // A face the change leaves alone keeps the entries read (measured: a
    // line drawn far off in a drawing saved after a line that put another
    // on the site again, opened again). A graded site's faces all keep
    // them: its lines do not change.
    if next.actor.is_some() || next.elements.is_some() {
        let met = next.drawn.as_ref().and_then(|d| d.met).map(|m| m.0);
        let touched: Vec<i32> = [next.actor, met].into_iter().flatten().filter_map(|k| arrangement.edges.get(k)).flat_map(|e| e.vertices.iter().map(|v| v.node)).collect();
        for f in 2..=arrangement.faces.len() {
            let id = arrangement.face_ids[f - 1];
            let Some((_, read)) = next.face_entries.iter().find(|(r, _)| *r == id) else { continue };
            if read.is_empty() || face_cycles(&arrangement, f as i32).iter().flatten().any(|h| touched.contains(&h.0) || touched.contains(&h.1)) {
                continue;
            }
            let entries: Option<Vec<(i32, i32)>> = read.iter().map(|&(id, k)| node_ids.iter().position(|n| *n == id).map(|n| (n as i32 + 1, k))).collect();
            if let Some(entries) = entries.filter(|e| e.iter().all(|(n, k)| arrangement.outgoing.get(*n as usize - 1).is_some_and(|o| (*k as usize) < o.len()))) {
                arrangement.faces[f - 1].entries = entries;
            }
        }
    }
    let a = &arrangement;
    let (met_member, met_at_end) = next.drawn.as_ref().and_then(|d| d.met).map_or((None, false), |m| (Some(m.0), m.1));
    // A segment of edge `e` that edge `o` runs along too.
    let runs_along = |e: usize, o: usize, i: usize| {
        let (Some(x), Some(y)) = (arrangement.edges.get(e), arrangement.edges.get(o)) else { return false };
        x.vertices.get(i + 1).is_some_and(|w| y.vertices.windows(2).any(|u| (u[0].node, u[1].node) == (x.vertices[i].node, w.node) || (u[1].node, u[0].node) == (x.vertices[i].node, w.node)))
    };
    // ... the met line put again last running along the drawn line splits
    // it as an earlier line's (measured: a line ended on a line's inner
    // point along its last segment).
    let met_along = match (met_member, next.actor) {
        (Some(o), Some(k)) if met_at_end => (0..arrangement.edges[k].vertices.len()).any(|i| runs_along(k, o, i)),
        _ => false,
    };
    // Opening a drawing whose lines an earlier opening marked 0x800 marks
    // 0x80 where an entry of the outside face starts on a line the last
    // session crossed (read 0x880): on the line leaving the entry's node
    // with the outside face on both sides, the first by angle (measured:
    // lines crossed, a line from objects added, saved and opened again
    // before a far line was drawn: (1050, 173.47) on the line crossing
    // itself, not the one going on north; (1000, 260), (1050, 92.5),
    // (1050, 50), (1050, 310); none where no line leaves the node so, nor
    // at an entry no crossed line passes; a drawing opened the first time
    // marks the entries it walks instead, see `open_marks`).
    let written = doc.civil_session_edges.iter().any(|(c, _)| *c == handle.value());
    // Lines the drawing was opened with that a change in this session split
    // keep their 0x80 (measured: lines crossed by a line from objects after
    // the drawing was opened, 0x8B0 through four later lines).
    let session_crossed: Vec<bool> = edge_ids.iter().zip(&from_file).map(|(id, f)| *f && doc.civil_session_crossed.contains(&(handle.value(), *id))).collect();
    let mut crossed_now: Vec<i32> = Vec::new();
    let crossed_read = |e: usize| from_file.get(e) == Some(&true) && members[e].read.as_ref().is_some_and(|r| r.flags & (READ_EDGE | CROSSED_EDGE) == READ_EDGE | CROSSED_EDGE);
    let entry_marks: Vec<(usize, usize)> = if !written && members.iter().zip(&from_file).any(|(m, f)| *f && m.read.as_ref().is_some_and(|r| r.flags & READ_EDGE != 0)) {
        next.outside_entries
            .iter()
            .filter_map(|&(id, _, _)| {
                let node = node_ids.iter().position(|n| *n == id)? as i32 + 1;
                if !a.edges.iter().enumerate().any(|(e, edge)| crossed_read(e) && edge.vertices.iter().any(|v| v.node == node)) {
                    return None;
                }
                let at = |n: i32| a.nodes[n as usize - 1].0;
                a.edges
                    .iter()
                    .enumerate()
                    .filter(|(e, _)| from_file.get(*e) == Some(&true))
                    .flat_map(|(e, edge)| edge.vertices.windows(2).enumerate().filter(|(_, w)| w[0].node == node && w[0].faces == (1, 1)).map(move |(i, w)| (e, i, w[1].node)))
                    .min_by(|x, y| {
                        let angle = |to: i32| {
                            let d = at(to) - at(node);
                            d.y.atan2(d.x).rem_euclid(std::f64::consts::TAU)
                        };
                        angle(x.2).total_cmp(&angle(y.2))
                    })
                    .map(|(e, i, _)| (e, i))
            })
            .collect()
    } else {
        Vec::new()
    };
    // The first change after a drawing is opened walks the outside face
    // from each of its entries but the first (the first half-edge leaving
    // the entry's node along the outside): a line the drawing was opened
    // with along the half-edge takes 0x80 where the segment starts, one
    // against it 0x40 (measured: a line crossing itself broken at its
    // node's second visit, squares at the corner after their crossing, a
    // line from the outside at its first point; the first entry's line
    // left whole).
    let open_marks: Vec<(usize, usize, i32)> = if written {
        Vec::new()
    } else {
        next.outside_entries
            .iter()
            .skip(1)
            .filter_map(|&(id, _, _)| {
                let node = node_ids.iter().position(|n| *n == id)? as i32 + 1;
                let to = *a.outgoing.get(node as usize - 1)?.iter().find(|t| a.halves.iter().any(|h| h.0 == (node, **t) && h.1 == 1))?;
                a.edges.iter().enumerate().filter(|(e, _)| opened[*e]).find_map(|(e, edge)| {
                    let at = |p: i32, q: i32| edge.vertices.windows(2).position(|w| w[0].node == p && w[1].node == q);
                    at(node, to).map(|i| (e, i, 0x80)).or_else(|| at(to, node).map(|i| (e, i, 0x40)))
                })
            })
            .collect()
    };
    // A graded site's record as read: it is kept whole when the write
    // gives back its fields and references (the handle stream's own
    // encoding included).
    let read = next.elements.is_some().then(|| object(doc, handle).cloned()).flatten();
    put_object(
        doc,
        "AECC_FEATURE_STYLE",
        handle,
        site,
        Vec::new(),
        |w| {
            for v in [tag, 0, 0, 32] {
                w.write_bit_long(v);
            }
            bits(w, "0111010");
            // A graded site's table and elements as read; else the members'
            // elevation points and the attached lot lines' records (see
            // [`crate::classes::aec::civil::LotLineAttachment`]).
            if let Some((bits, _, _)) = &next.elements {
                for b in bits {
                    w.write_bit(*b);
                }
            } else {
            let mut table = Vec::new();
            for (m, keys) in members.iter().zip(&point_keys) {
                for (i, _) in m.elevation_points.iter().enumerate().filter(|e| *e.1) {
                    table.push((keys[i], i, m.elevations[i]));
                }
            }
            // The attached lot lines' entries (form 15) share the table.
            let attached: Vec<&crate::classes::aec::civil::LotLineAttachment> = next.attachments.iter().filter(|a| edge_ids.contains(&a.edge)).collect();
            let order = hash_order(table.len() + attached.len());
            /// A table entry: its key, then an elevation point (index, z)
            /// or an attached lot line.
            type Entry<'a> = (i32, Option<(usize, f64)>, Option<&'a crate::classes::aec::civil::LotLineAttachment>);
            let mut entries: Vec<Entry<'_>> = table.iter().map(|&(key, index, z)| (key, Some((index, z)), None)).collect();
            entries.extend(attached.iter().map(|a| (a.key, None, Some(*a))));
            entries.sort_by_key(|t| (order(t.0), t.0));
            let next_key = next_key.max(attached.iter().map(|a| a.key + 1).max().unwrap_or(0));
            w.write_bit_long(next_key);
            w.write_bit_long(entries.len() as i32);
            for &(key, point, attachment) in &entries {
                w.write_bit_long(key);
                match (point, attachment) {
                    (Some((index, _)), _) => {
                        w.write_bit_long(21);
                        w.write_bit_double(index as f64);
                        bits(w, "10000000000101010");
                    }
                    (None, Some(a)) => {
                        w.write_bit_long(15);
                        w.write_bit_double(a.index);
                        for k in (0..17).rev() {
                            w.write_bit(a.key_bits >> k & 1 != 0);
                        }
                    }
                    #[expect(clippy::unreachable, reason = "every entry has a point or an attachment")]
                    (None, None) => unreachable!(),
                }
                for v in [key, 0, 0] {
                    w.write_bit_long(v);
                }
                if let Some((_, z)) = point {
                    w.write_bit_double(z);
                    w.write_bit(false);
                    w.write_bit_long(0);
                }
            }
            w.write_bit_long(if attached.is_empty() && next.attachment_next == 0 { 1 } else { next.attachment_next.max(attached.iter().map(|a| a.id + 1).max().unwrap_or(1)) });
            w.write_bit_long(attached.len() as i32);
            for a in &attached {
                for v in [a.id, 0, a.id, super::super::topology::ATTACHED_LOT_LINE] {
                    w.write_bit_long(v);
                }
                w.write_bit_double(a.angle);
                for v in [a.key, 0, a.edge, 1] {
                    w.write_bit_long(v);
                }
            }
            }
            w.write_bit_long(0x8000_0001_u32 as i32);
            // The node records in the application's hash order: eight
            // buckets by id mod 8, each in id order.
            let nodes = a.nodes.len();
            let bucket = hash_order_of(hash_buckets(nodes).max(next.node_buckets));
            let mut order: Vec<usize> = (0..nodes).collect();
            let rank = |id: i32| next.node_listed.iter().position(|x| *x == id).unwrap_or(usize::MAX);
            order.sort_by_key(|i| (bucket(node_ids[*i]), rank(node_ids[*i]), node_ids[*i]));
            let ids: Vec<i32> = order.iter().map(|i| node_ids[*i]).collect();
            w.write_bit_long(next_node);
            w.write_bit_long(nodes as i32);
            w.write_bit_long(ids.first().copied().unwrap_or(0));
            for (k, i) in order.iter().enumerate() {
                let (p, z) = a.nodes[*i];
                let z = node_z[*i].unwrap_or(z);
                for v in [p.x, p.y, z] {
                    w.write_bit_double(v);
                }
                bits(w, "010");
                w.write_bit_long(ids.get(k + 1).copied().unwrap_or(0));
            }
            w.write_bit_long(next.next_edge.max(edge_ids.iter().max().map_or(1, |m| m + 1)));
            // A removed member's slot stays where it was (a lone 2).
            let vacant = &next.vacant;
            w.write_bit_long((members.len() + vacant.len()) as i32);
            let mut slot = 0;
            // An attached lot line's key is listed by the member its start
            // lies on (the frontage: after its elevation points' keys, in
            // the order the starts come along it), and in the attached
            // line's second closing list (measured: SL2's frontage `BL 1,
            // BL 1`, the slide line's lists `(), (1), ()`; FF1's frontage
            // `(1, 2)` for its two lines).
            let mut hosted: Vec<Vec<(usize, i32)>> = vec![Vec::new(); members.len()];
            let mut own_key: Vec<Option<i32>> = vec![None; members.len()];
            for at in next.attachments.iter() {
                let Some(j) = edge_ids.iter().position(|id| *id == at.edge) else { continue };
                own_key[j] = Some(at.key);
                let Some(start) = a.edges[j].vertices.first().map(|v| v.node) else { continue };
                if let Some((h, k)) = a.edges.iter().enumerate().filter(|(h, _)| *h != j).find_map(|(h, e)| e.vertices.iter().position(|v| v.node == start).map(|k| (h, k))) {
                    hosted[h].push((k, at.key));
                }
            }
            for list in &mut hosted {
                list.sort_unstable();
            }
            // The points where a line from objects meets loose ends inside
            // a face (segments of the site before it with that face on
            // both sides).
            let touches: Vec<i32> = next
                .actor
                .filter(|_| next.marks == Marks::FromObjects)
                .and_then(|k| {
                    let old = arrangement_of(&members[..k], next.outside).ok()?;
                    let loose = |p: Vector2| {
                        old.edges.iter().any(|e| {
                            e.vertices.windows(2).any(|w| {
                                let (s, q) = (old.nodes[w[0].node as usize - 1].0, old.nodes[w[1].node as usize - 1].0);
                                let d = q - s;
                                let len2 = d.x * d.x + d.y * d.y;
                                let t = ((p.x - s.x) * d.x + (p.y - s.y) * d.y) / len2.max(f64::MIN_POSITIVE);
                                w[0].faces.0 == w[0].faces.1 && w[0].faces.0 >= 2 && t > 1e-9 && t < 1.0 - 1e-9 && ((p.x - s.x) * d.y - (p.y - s.y) * d.x).abs() <= 1e-6 * len2.sqrt()
                            })
                        })
                    };
                    Some(a.edges.get(k)?.vertices.iter().filter(|v| v.inserted && loose(a.nodes[v.node as usize - 1].0)).map(|v| v.node).collect())
                })
                .unwrap_or_default();
            for &e in &edge_slots {
                let (m, edge, member_keys) = (&members[e], &a.edges[e], &point_keys[e]);
                let n = edge.vertices.len();
                let closed = m.closed();
                // A feature line's edge takes 0x80 once another member's
                // change splits it; the member the change came from as
                // [`Marks`] says. A line the drawing was opened with keeps
                // its 0x80 only when this change splits it again (measured:
                // c20 opened, a line crossing others than its marked ones).
                let actor = next.actor == Some(e);
                let crossed = match (m.kind, &m.read) {
                    (MemberKind::FeatureLine, _) if actor => match next.marks {
                        Marks::Created | Marks::FromObjects => edge.crossed,
                        Marks::Moved => m.read.as_ref().map_or(edge.crossed, |r| r.flags & CROSSED_EDGE != 0),
                        Marks::Drawn | Marks::Reelevated => met_along,
                    },
                    (MemberKind::FeatureLine, Some(r)) if met_member == Some(e) => r.flags & CROSSED_EDGE != 0 && (!from_file[e] || session_crossed[e]),
                    (MemberKind::FeatureLine, Some(r)) => (r.flags & CROSSED_EDGE != 0 && (!from_file[e] || session_crossed[e])) || edge.vertices.iter().any(|v| v.inserted && !r.inserted.iter().any(|(q, _, _)| same_solved_point(*q, a.nodes[v.node as usize - 1].0))),
                    _ => edge.crossed,
                };
                let flags = match m.kind {
                    MemberKind::Alignment | MemberKind::Profile => ALIGNMENT_EDGE,
                    MemberKind::FeatureLine => FEATURE_LINE_EDGE | m.closed as i32,
                    MemberKind::LotLine { closed } => LOT_LINE_EDGE | closed as i32,
                } | if crossed { CROSSED_EDGE } else { 0 }
                    | m.read.as_ref().map_or(0, |r| r.flags & READ_EDGE);
                // An edge without points keeps the flags read (0x10), and so
                // does an edge the new member left as read (PD01's lot line
                // after a feature line crossed it: 0x831).
                let as_read = m.read.as_ref().is_some_and(|r| {
                    let own = edge.vertices.iter().filter(|v| !v.inserted).count();
                    own == r.points.len() && edge.vertices.iter().filter(|v| v.inserted).all(|v| r.inserted.iter().any(|(q, _, _)| same_solved_point(*q, a.nodes[v.node as usize - 1].0)))
                });
                let flags = if n == 0 || as_read { m.read.as_ref().map_or(flags, |r| r.flags) } else { flags };
                // ... but for the 0x80 of a line the drawing was opened with,
                // which the change did not split again (see `crossed`).
                let flags = if n > 0 && as_read && from_file[e] && !session_crossed[e] && !crossed { flags & !CROSSED_EDGE } else { flags };
                if from_file[e] && flags & CROSSED_EDGE != 0 && (crossed || session_crossed[e]) {
                    crossed_now.push(edge_ids[e]);
                }
                let lot_line = matches!(m.kind, MemberKind::LotLine { .. });
                let flags = if new_line.is_some() && lot_line {
                    let by_others = edge.vertices.iter().any(|v| v.inserted && !on_feature_lines.contains(&v.node));
                    (flags | 0x800) & if by_others { !0 } else { !CROSSED_EDGE }
                } else {
                    flags
                };
                let flags = if opened[e] { flags | READ_EDGE } else { flags };
                let marked = new_line.is_some() && lot_line && met_by_new[e];
                while vacant.contains(&slot) {
                    w.write_bit_long(2);
                    slot += 1;
                }
                slot += 1;
                for v in [0, edge_ids[e], flags, n as i32, 0] {
                    w.write_bit_long(v);
                }
                let last_member = e + 1 == members.len();
                let keys: Vec<i32> = member_keys.iter().copied().filter(|k| *k != 0).collect();
                let fresh = matches!(next.marks, Marks::Drawn | Marks::FromObjects | Marks::Reelevated);
                // A line from objects marks the newest of the crossings it
                // adds to a line only past a mark the line holds (measured:
                // (1000, 300) past (1000, 260), (1000, 310) past (1000, 300);
                // (1010, 200) and (1010, 210) 0x430 on lines without one,
                // (1000, 205) before (1000, 340)).
                let newest_crossing = if fresh && !actor && !(met_member == Some(e) && met_at_end) && m.kind == MemberKind::FeatureLine {
                    m.read.as_ref().and_then(|r| {
                        let read_at = |v: &super::arrangement::Vertex| r.inserted.iter().filter(|(q, _, _)| same_solved_point(*q, a.nodes[v.node as usize - 1].0)).map(|x| x.2).next();
                        let k = edge.vertices.iter().enumerate().filter(|(_, v)| v.inserted && read_at(v).is_none()).max_by_key(|(_, v)| id_of(v.node)).map(|(k, _)| k);
                        // A line the new one meets at its end alone marks its
                        // point nearest that end, a crossing or its own
                        // (measured: lines drawn through (1080, 40), the end
                        // of a line crossed at (1050, 40), and through
                        // (1040, 230), the end of one with its own point
                        // (1030, 230) before it).
                        let k = k.or_else(|| {
                            let new = &a.edges[next.actor?].vertices;
                            let meets = |v: Option<&super::arrangement::Vertex>| v.is_some_and(|v| !v.inserted && new.iter().any(|u| u.node == v.node));
                            if meets(edge.vertices.last()) {
                                edge.vertices.len().checked_sub(2)
                            } else if meets(edge.vertices.first()) {
                                (edge.vertices.len() > 1).then_some(1)
                            } else {
                                None
                            }
                        })?;
                        let marked_before = edge.vertices[..k].iter().any(|v| v.inserted && read_at(v).is_some_and(|f| f & 0x40 != 0));
                        (next.marks != Marks::FromObjects || marked_before).then(|| edge.vertices[k].node)
                    })
                } else {
                    None
                };
                // An open drawn line crossing a line more than once marks
                // all those crossings (measured: lines across a line twice,
                // from the outside and on out of a closed one; a closed
                // line marks the newest alone).
                let also: Vec<i32> = match (newest_crossing, &m.read) {
                    (Some(_), Some(r)) if next.marks == Marks::Drawn && next.actor.is_some_and(|k| !members[k].closed()) => {
                        let new = next.actor.map_or(&[][..], |k| &a.edges[k].vertices[..]);
                        edge.vertices.iter().filter(|v| v.inserted && new.iter().any(|u| u.node == v.node) && !r.inserted.iter().any(|(q, _, _)| same_solved_point(*q, a.nodes[v.node as usize - 1].0))).map(|v| v.node).collect()
                    }
                    _ => Vec::new(),
                };
                let last_new = m.read.as_ref().and_then(|r| edge.vertices.iter().rposition(|v| v.inserted && !r.inserted.iter().any(|(q, _, _)| same_solved_point(*q, a.nodes[v.node as usize - 1].0))));
                let mut own = 0;
                // A newest feature line that crosses another member marks
                // its points as the others' are (FX01, FX03).
                let meets = m.kind == MemberKind::FeatureLine && edge.vertices.iter().any(|v| v.inserted);
                // ... up to its last crossing: the points after it are marked
                // as a newest line's (measured: drawn and from objects, the
                // crossing on the first of three segments).
                let last_crossing = edge.vertices.iter().rposition(|v| v.inserted);
                for (i, v) in edge.vertices.iter().enumerate() {
                    let read = m.read.as_ref().and_then(|r| {
                        if v.inserted {
                            // A node the line passes twice (a loop's) is read
                            // once a visit, each with its own marks (0x80 on
                            // the second): the visits match in order.
                            let p = a.nodes[v.node as usize - 1].0;
                            let visit = edge.vertices[..i].iter().filter(|u| u.inserted && u.node == v.node).count();
                            r.inserted.iter().filter(|(q, _, _)| same_solved_point(*q, p)).nth(visit).map(|x| x.2)
                        } else {
                            r.points.get(own).copied()
                        }
                    });
                    // The newest member's points and the nodes crossings
                    // added keep the marks read (WP05: an inserted node of
                    // the member before the newest keeps 0x10).
                    // ... but a line a drawn line crosses again takes both
                    // side marks back at a crossing that held one (measured:
                    // a line from objects across a face, 0x420 at its
                    // crossings, crossed after the drawing is opened: 0x430),
                    // as does the line put on the site just before a line
                    // from objects, in the session or after the drawing is
                    // opened (measured: lines from objects one after
                    // another, crossed or not: 0x420 and 0x410 to 0x430)
                    // where the segment on borders a face the new line split
                    // (measured: 0x420 kept beside a face it leaves whole).
                    let beside_split = [v.faces.0, v.faces.1].iter().any(|f| *f >= 2 && next.split_faces.contains(&a.face_id(*f)));
                    let marks = read.filter(|_| last_member || v.inserted).map(|f| f & READ_POINT).map(|f| if v.inserted && !actor && ((next.marks == Marks::Drawn && last_new.is_some()) || (next.marks == Marks::FromObjects && next.actor == Some(e + 1) && beside_split)) && matches!(f, 0x10 | 0x20) { READ_POINT } else { f });
                    let elevation_point = !v.inserted && m.elevation_points[own];
                    own += !v.inserted as usize;
                    let last = i + 1 == n && !closed;
                    let arc = v.bulge.filter(|_| !last);
                    // A closed line's last PI keeps 0x20 alone even where the line
                    // meets others (measured: a closed drawn line crossing a
                    // line twice).
                    let follows = i + 2 < n || (closed && i + 1 < n) || !last_member || (meets && !(closed && i + 1 == n) && last_crossing.is_some_and(|k| i <= k));
                    // A node the newest line passes on another line's end is
                    // marked shared as well (measured: (1080, 40)).
                    let on_end = actor && v.inserted && a.edges.iter().enumerate().any(|(k, o)| k != e && !(met_at_end && met_member == Some(k)) && !members[k].closed() && [o.vertices.first(), o.vertices.last()].iter().flatten().any(|u| u.node == v.node));
                    // ... and so is the met line's point the drawn line starts
                    // or ends on.
                    let on_met = met_member == Some(e) && !v.inserted && a.edges.get(next.actor.unwrap_or(usize::MAX)).is_some_and(|d| [d.vertices.first(), d.vertices.last()].iter().flatten().any(|u| u.node == v.node));
                    // ... and, under the met line put again along it, every
                    // other line's own point the drawn line passes but the met one's (see
                    // `met_along`).
                    let passed = actor && met_along && v.inserted && a.edges.iter().enumerate().any(|(k, o)| k != e && met_member != Some(k) && o.vertices.iter().any(|u| u.node == v.node && !u.inserted));
                    let shared = if v.shared || on_end || on_met || passed { SHARED_NODE } else { 0 };
                    let flags = if last {
                        (if opened[e] { 2 } else if m.read.as_ref().is_some_and(|r| r.flags & READ_EDGE != 0) { 2 | read.unwrap_or(10) & 8 } else { 10 }) | shared
                    } else if let Some(marks) = marks {
                        (if elevation_point { 0x40_0400 } else if v.inserted { 0x400 } else { 2 }) | marks | if i == 0 && edge.loose_start { 0x80 } else { 0 } | if arc.is_some() { ARC_EDGE } else { 0 } | shared
                    } else {
                        (if elevation_point { 0x40_0400 } else if v.inserted { 0x400 } else { 2 }) | if follows { 0x30 } else if closed { 0x20 } else { 0 } | if i == 0 && edge.loose_start { 0x80 } else { 0 } | if arc.is_some() { ARC_EDGE } else { 0 } | shared
                    };
                    // An earlier line's own points keep a side mark they were
                    // read with (measured: a line starting on another's end
                    // across a face it split, 0x800012, opened again; a point
                    // read without both takes them again, 2 to 0x32, as does
                    // a closed line's last point, 0x22 to 0x32).
                    let flags = match read {
                        Some(f) if !actor && !last_member && !closed && !v.inserted && !last && matches!(f & 0x30, 0x10 | 0x20) => (flags & !0x30) | (f & 0x30),
                        _ => flags,
                    };
                    // A stretch along an earlier member's line starts at a
                    // point without the follow marks (WC64).
                    // ... the met line put again last counting as the later
                    // one (see `met_along`).
                    let pair = if actor { met_member } else if met_member == Some(e) { next.actor } else { None };
                    let along = match pair {
                        Some(o) if met_along && runs_along(e, o, i) && matches!(v.along, 0x1000 | 0x2000) => v.along ^ 0x3000,
                        _ => v.along,
                    };
                    let flags = if along & 0x1000 != 0 || along != v.along { (flags & !0x30) | along } else { flags | along };
                    // The marks a feature line meeting lot lines set keep as
                    // read (PD01: 0x800 on the lot line's points, 0x80 on its
                    // first, 0x800000 on the crossings, 0x40 on the line's
                    // last crossing).
                    let flags = flags | read.map_or(0, |f| f & (0x800 | SHARED_NODE | 0x80 | 0x40));
                    let flags = flags | open_marks.iter().filter(|m| (m.0, m.1) == (e, i)).map(|m| m.2).fold(0, |x, y| x | y);
                    let flags = if entry_marks.contains(&(e, i)) { flags | 0x80 } else { flags };
                    // A line another member's change split marks the newest
                    // of the crossings it took 0x40, its others not (one mark
                    // a line: measured over lines drawn one after another),
                    // but for the object model's lines and edits in plan. A
                    // line the drawing was opened with keeps the marks read
                    // that no new crossing follows along it (measured: 0x40
                    // at (1000, 260) and at a new (1000, 45) before it; at
                    // (1000, 300) cleared by a new (1000, 310) after it).
                    let kept = if from_file[e] && last_new.is_some_and(|k| k < i) { read.map_or(0, |f| f & 0x40) } else { 0 };
                    let flags = match newest_crossing {
                        Some(node) if v.inserted => (flags & !0x40) | kept | if v.node == node || also.contains(&v.node) { 0x40 } else { 0 },
                        Some(node) if v.node == node => flags | 0x40,
                        _ => flags,
                    };
                    // A line's points starting a segment across a region it
                    // split lose a side mark (see `split_kept`); a line from
                    // objects keeps both where it also reaches into the face
                    // it splits (measured: (1010, 195) to (1010, 220), 0xB2
                    // and 0x430).
                    let objects = next.marks == Marks::FromObjects;
                    let reaches = |f: i32| edge.vertices.iter().any(|u| u.faces == (f, f));
                    let splits_here = !objects || (v.faces.0 != v.faces.1 && !reaches(v.faces.0) && !reaches(v.faces.1));
                    // ... but under the met line put again along it, only
                    // where the part on its second side keeps an id read,
                    // the one on its first side a new one (measured: one
                    // such segment of six).
                    let old_id = |f: i32| a.face_id(f) < next.face_next.1;
                    let flags = if actor && met_along && !last && v.faces.0 >= 2 && old_id(v.faces.1) && !old_id(v.faces.0) && next.split_faces.contains(&a.face_id(v.faces.1)) { flags & !0x10 } else { flags };
                    let flags = if actor && !met_along && !last && splits_here && next.split_faces.contains(&a.face_id(v.faces.0)) && next.split_faces.contains(&a.face_id(v.faces.1)) {
                        flags & if next.split_kept.contains(&a.face_id(v.faces.0)) { !0x20 } else { !0x10 }
                    } else {
                        flags
                    };
                    // ... but for a line from objects keeps both where its
                    // segment ends at a loose end inside the face it met
                    // after this point (its crossing numbered after it;
                    // measured: lines from objects across a face with
                    // loose ends inside, both ways, 0x430 up to each loose
                    // end met later).
                    let flags = if actor && objects && v.inserted && !last && edge.vertices.get(i + 1).is_some_and(|u| touches.contains(&u.node) && id_of(u.node) > id_of(v.node)) { flags | 0x30 } else { flags };
                    // A drawn line closing a face off the outside between two
                    // other lines, the face on its first side, loses 0x10 at
                    // the first crossing where it also meets a face it did
                    // not close (measured: lines past two lines' loose ends
                    // reaching into a face or splitting one, 0x420; one
                    // ending outside, also past a loose end across four
                    // lines, and a line's own loops, 0x430).
                    let on_other = |node: i32| a.edges.iter().enumerate().any(|(k, o)| k != e && o.vertices.iter().any(|u| u.node == node));
                    let closes = v.inserted && on_other(v.node) && edge.vertices.get(i + 1).is_some_and(|u| u.inserted && on_other(u.node));
                    let ends_outside = n >= 2 && edge.vertices[n - 2].faces == (1, 1) && !closed;
                    let flags = if actor && closes && !ends_outside && next.marks != Marks::FromObjects && v.faces.1 == 1 && v.faces.0 >= 2 && edge.vertices.iter().any(|u| [u.faces.0, u.faces.1].iter().any(|f| *f >= 2 && *f != v.faces.0)) { flags & !0x10 } else { flags };
                    // A drawn line reaching into a face it does not split (a
                    // segment with the face on both sides) starts without the
                    // follow marks (measured: lines from the outside or from
                    // inside a face ending in it or past its side, 0x82; lines
                    // with their loose ends outside, 0xB2), unless it starts
                    // outside and closes a new face off it (measured: (1070,
                    // 45) to (1040, 55) past two lines' loose ends, 0xB2;
                    // the other way, 0x82).
                    let closes_outside = edge.vertices.first().is_some_and(|u| u.faces == (1, 1)) && edge.vertices.iter().any(|u| u.faces.0 != u.faces.1 && (u.faces.0 == 1 || u.faces.1 == 1));
                    // A line from objects does so where it reaches into a face
                    // it does not split as well (measured: from the outside
                    // both ways to a point inside a face, 0x82; from and to
                    // points inside a face it splits, 0xB2).
                    let reaches_unsplit = edge.vertices.iter().any(|u| u.faces.0 == u.faces.1 && u.faces.0 >= 2 && (next.marks == Marks::Drawn || !next.split_faces.contains(&a.face_id(u.faces.0))));
                    // A line drawn to another's point puts that line on the
                    // site again last, as a drawn line (see [`drawn_numbering`]):
                    // its first point without the follow marks unless it
                    // closes a face off the outside, a point of its own starting a
                    // segment between two faces loses 0x10, as does any point
                    // starting one between a face and the outside (measured:
                    // a line drawn to a line's loose end closing a region off
                    // the outside, its crossing before the end), and the drawn
                    // line's node met before that line takes 0xB0, 0x40 too
                    // where it is a crossing alone; drawn from the point, the
                    // line marks it 0x80 (measured: lines drawn to a line's
                    // inner point and end, also along its last segment, and
                    // from its inner point).
                    let again = met_member == Some(e) && met_at_end;
                    // ... and one from another's point between a face it
                    // closes off the outside and the outside, only 0x20
                    // (measured: from a line's loose end into a face).
                    let off = edge.vertices.first().is_some_and(|u| (u.faces.0 >= 2) != (u.faces.1 >= 2) && (u.faces.0 == 1 || u.faces.1 == 1)) && met_member.is_some() && !met_at_end;
                    let flags = if ((actor && reaches_unsplit) || again) && i == 0 && matches!(next.marks, Marks::Drawn | Marks::FromObjects) && !(next.marks == Marks::Drawn && closes_outside) { flags & if actor && off { !0x20 } else { !0x30 } } else { flags };
                    let flags = if again && i > 0 && !last && v.along == 0 && v.faces.0 != v.faces.1 && v.faces.0 >= 2 && ((!v.inserted && v.faces.1 >= 2) || v.faces.1 == 1) { flags & !0x10 } else { flags };
                    let flags = if on_met && !met_at_end && !last { flags | 0x80 } else { flags };
                    // ... as does, under the met line put again along it,
                    // another line's point where the drawn line runs along
                    // its segment (measured: (1030, 120), 0x20F2).
                    // ponytail: one sample; a stretch along a line's middle
                    // segment is taken to mark its start alike.
                    let flags = if met_along && !actor && met_member != Some(e) && next.actor.is_some_and(|k| runs_along(e, k, i)) { flags | 0x80 } else { flags };
                    let met_from = met_member.filter(|_| actor && met_at_end).and_then(|o| edge.vertices.iter().position(|u| a.edges[o].vertices.iter().any(|w| w.node == u.node)));
                    let pure = !a.edges.iter().any(|o| o.vertices.iter().any(|u| u.node == v.node && !u.inserted));
                    let flags = if met_from == Some(i + 1) && v.inserted { flags | 0xB0 | if pure { 0x40 } else { 0 } } else { flags };
                    let flags = if (actor || next.actor.is_none()) && m.read.as_ref().is_some_and(|r| r.plain.contains(&own.wrapping_sub(1))) && !v.inserted { flags & !0x30 } else { flags };
                    let flags = if marked {
                        flags | if i == 0 { 0x80 } else { 0 } | if splits { 0x800 } else { 0 } | if v.inserted && on_feature_lines.contains(&v.node) { SHARED_NODE } else { 0 }
                    } else {
                        flags
                    };
                    let (left, right) = (a.face_id(v.faces.0), a.face_id(v.faces.1));
                    // A graded site's lines keep their points' marks as read
                    // (measured: bg2's lines on the graded line's points,
                    // 0x32 and 0x800032 where the rules above give 0x800032
                    // and 0x8000B2).
                    let flags = match read {
                        Some(f) if next.elements.is_some() => f,
                        _ => flags,
                    };
                    for x in [if last { 2 } else if arc.is_some() { 1 } else { 0 }, flags, id_of(v.node), left, right] {
                        w.write_bit_long(x);
                    }
                    if let Some(bulge) = arc {
                        w.write_bit_double(bulge);
                        w.write_bit_long(0);
                    }
                }
                let carried = next.elements.as_ref().and(next.closing.iter().find(|c| c.0 == edge_ids[e]));
                if let Some((_, lists)) = carried {
                    for list in lists {
                        w.write_bit_long(list.len() as i32);
                        for &v in list {
                            w.write_bit_long(v);
                        }
                    }
                } else {
                let keys: Vec<i32> = keys.into_iter().chain(hosted[e].iter().map(|h| h.1)).collect();
                w.write_bit_long(keys.len() as i32);
                for v in keys.iter().copied() {
                    w.write_bit_long(v);
                }
                w.write_bit_long(0);
                match own_key[e] {
                    Some(k) => {
                        w.write_bit_long(1);
                        w.write_bit_long(k);
                    }
                    None => w.write_bit_long(0),
                }
                w.write_bit_long(0);
                }
            }
            for _ in slot..members.len() + vacant.len() {
                w.write_bit_long(2);
            }
            let p = a.faces.len().saturating_sub(1) as i32;
            w.write_bit_long(a.next_face.max(next.next_face));
            w.write_bit_long(a.faces.len() as i32);
            for &i in &face_slots {
                let f = &a.faces[i];
                // The outside face's flags lose 8 once a member has an
                // elevation point or its elevations were edited.
                let flags = if i == 0 && (next.edited || opened.contains(&true) || members.iter().any(|m| m.elevation_points.contains(&true))) { f.flags & !8 } else { f.flags };
                // A siteless feature line's outside face is flagged as a
                // siteless companion's (FW02, FW03: 7).
                let flags = if i == 0 && next.companion.is_some() { 7 } else { flags };
                for v in [a.face_ids[i], a.face_ids[i], flags, f.entries.len() as i32] {
                    w.write_bit_long(v);
                }
                // The outside face keeps the entries read of the loops the
                // change left alone. A loop the new line meets is named by
                // the first whole half-edge after the line's run from its
                // last numbered crossing toward its start; a drawn line
                // puts it after the others, a line from objects in its
                // place, but leaves it in the session that wrote the
                // container (measured: lines across and into the network,
                // in a session and after the drawing is opened, drawn
                // either way). A new loop takes the arrangement's.
                let kept: Option<Vec<(i32, i32)>> = (i == 0 && !next.outside_entries.is_empty()).then(|| {
                    let loops = face_cycles(a, 1);
                    let old = next.actor.filter(|_| !written && next.marks == Marks::FromObjects).and_then(|k| arrangement_of(&members[..k], next.outside).ok());
                    let new_line: Vec<i32> = next.actor.and_then(|k| a.edges.get(k)).map(|e| e.vertices.iter().map(|v| v.node).collect()).unwrap_or_default();
                    let from_outside = next.actor.and_then(|k| a.edges.get(k)).and_then(|e| e.vertices.first()).is_some_and(|v| v.faces == (1, 1));
                    let on_line = |h: &(i32, i32)| new_line.windows(2).any(|w| (w[0], w[1]) == *h || (w[1], w[0]) == *h);
                    let met = |l: &Vec<(i32, i32)>| l.iter().any(on_line);
                    let objects = next.marks == Marks::FromObjects;
                    let met_start = next.drawn.as_ref().is_some_and(|d| d.met.is_some_and(|m| !m.1));
                    let renamed_by = |new_line: &[i32], from_outside: bool, l: &Vec<(i32, i32)>| -> Option<(i32, i32)> {
                        let on_line = |h: &(i32, i32)| new_line.windows(2).any(|w| (w[0], w[1]) == *h || (w[1], w[0]) == *h);
                        let fresh = |n: i32| new_line.contains(&n) && node_ids[n as usize - 1] >= next.node.max(1);
                        // A loop of the new line alone is named, in the
                        // session that wrote the container, where the line
                        // first comes back to a point of its own, by the
                        // half-edge back along it (measured: lines crossing
                        // themselves once and twice); after the drawing is
                        // opened it takes the arrangement's.
                        if l.iter().all(on_line) {
                            if !written {
                                return None;
                            }
                            let j = (1..new_line.len()).find(|j| new_line[..*j].contains(&new_line[*j]))?;
                            let h = (new_line[j], new_line[j - 1]);
                            return l.contains(&h).then(|| (h.0, a.outgoing[h.0 as usize - 1].iter().position(|t| *t == h.1).unwrap_or(0) as i32));
                        }
                        // ... a line drawn from another's point from its first
                        // crossing (measured: from lines' loose ends across two
                        // and three lines, closing regions off the outside).
                        let candidates = l.iter().map(|h| h.0).filter(|n| fresh(*n) && a.degree[*n as usize - 1] > 2);
                        let c = if met_start { candidates.min_by_key(|n| new_line.iter().position(|x| x == n)) } else { candidates.max_by_key(|n| node_ids[*n as usize - 1]) }?;
                        let at = new_line.iter().position(|n| *n == c)?;
                        let n = l.len();
                        let toward_start = |i: &usize| l[*i].0 == c && on_line(&l[*i]) && new_line.iter().position(|x| *x == l[*i].1).is_some_and(|j| j < at);
                        // A line from objects from the outside names the
                        // loop by its half-edge from `c` on along it to
                        // another line (measured: lines closing a region
                        // off the outside both ways, after the drawing is
                        // opened).
                        let on_from = |i: &usize| l[*i].0 == c && on_line(&l[*i]) && a.degree[l[*i].1 as usize - 1] > 2;
                        if let Some(i) = (0..n).find(on_from).filter(|_| from_outside && objects) {
                            return Some((c, a.outgoing[c as usize - 1].iter().position(|t| *t == l[i].1)? as i32));
                        }
                        let h = match (0..n).find(toward_start) {
                            // A loose end back to `c` is passed, and a run
                            // on to another crossing, with the pieces after
                            // them.
                            Some(i) if (i..i + n).map(|j| l[j % n]).take_while(on_line).any(|h| h.1 == c) => (i..i + n).map(|j| l[j % n]).skip_while(|h| h.1 != c).skip(1).find(|h| !on_line(h) && !fresh(h.0) && !fresh(h.1))?,
                            // After the drawing is opened, a line that
                            // starts outside names the loop by its half-edge
                            // back from `c` (measured: lines from the
                            // outside across two lines, drawn both ways).
                            Some(i) if from_outside && !written => l[i],
                            Some(i) => (i..i + n).map(|j| l[j % n]).skip_while(on_line).find(|h| !fresh(h.0) && !fresh(h.1))?,
                            // A line drawn from another's point straight to
                            // `c` and on inside a face names it by its first
                            // half-edge (measured: a line from a line's loose
                            // end across one line into a face, closing a region
                            // off the outside; on out of the face, not).
                            None => {
                                let i = (0..n).find(|i| on_line(&l[*i]) && (l[*i].0 == c || l[*i].1 == c))?;
                                let beyond = l.iter().any(|h| on_line(h) && [h.0, h.1].iter().any(|n| new_line.iter().position(|x| x == n).is_some_and(|j| j > at)));
                                if met_start && !beyond && l[i].1 == c && new_line.first() == Some(&l[i].0) {
                                    l[i]
                                } else {
                                    (i..i + n).map(|j| l[j % n]).skip_while(on_line).find(|h| !fresh(h.0) && !fresh(h.1))?
                                }
                            }
                        };
                        Some((h.0, a.outgoing[h.0 as usize - 1].iter().position(|t| *t == h.1)? as i32))
                    };
                    let renamed = |l: &Vec<(i32, i32)>| renamed_by(&new_line, from_outside, l);
                    // A line drawn to another's point puts that line on the
                    // site again last: a loop it meets is named after it.
                    let reput: Vec<i32> = met_member.filter(|_| met_at_end).and_then(|o| a.edges.get(o)).map(|e| e.vertices.iter().map(|v| v.node).collect()).unwrap_or_default();
                    let reput_from_outside = met_member.filter(|_| met_at_end).and_then(|o| a.edges.get(o)).and_then(|e| e.vertices.first()).is_some_and(|v| v.faces == (1, 1));
                    let met_again = |l: &Vec<(i32, i32)>| l.iter().any(|h| reput.windows(2).any(|w| (w[0], w[1]) == *h || (w[1], w[0]) == *h));
                    let loop_of = |node: i32, to: i32| loops.iter().position(|l| l.contains(&(node, to)));
                    let mut out: Vec<(i32, i32)> = Vec::new();
                    let mut named: Vec<usize> = Vec::new();
                    for &(id, k, degree) in &next.outside_entries {
                        let Some(node) = node_ids.iter().position(|n| *n == id).map(|n| n as i32 + 1) else { continue };
                        let Some(around) = a.outgoing.get(node as usize - 1) else { continue };
                        let Some(&to) = around.get(k as usize) else { continue };
                        let outside = |to: i32| a.halves.iter().any(|h| h.0 == (node, to) && h.1 == 1);
                        if around.len() != degree || !outside(to) {
                            continue;
                        }
                        // The first change after the drawing is opened
                        // names each entry by the first half-edge leaving
                        // its node along the outside (measured: c20's
                        // crossings of lines with themselves, 3 to 1, and
                        // (1000, 220), 2 to 0, opened and a line added).
                        let read_k = k;
                        let k = if written { k } else { around.iter().position(|t| outside(*t)).map_or(k, |j| j as i32) };
                        let Some(l) = loop_of(node, to) else { continue };
                        if named.contains(&l) || ((met(&loops[l]) || met_again(&loops[l])) && next.marks == Marks::Drawn) {
                            continue;
                        }
                        named.push(l);
                        // A line from objects leaves the loop's entry in
                        // the session that wrote the container, and after
                        // the drawing is opened where the entry read
                        // already named the first half-edge out of its node
                        // along the outside before the line came (measured:
                        // lines from objects across the outside loop of two
                        // drawings, one entry named so, one not).
                        let p = a.nodes[node as usize - 1].0;
                        let first_before = old.as_ref().and_then(|o| {
                            let n = o.nodes.iter().position(|q| same_solved_point(q.0, p))? + 1;
                            o.outgoing[n - 1].iter().position(|t| o.halves.iter().any(|h| h.0 == (n as i32, *t) && h.1 == 1))
                        });
                        let moved = first_before.is_none_or(|j| j as i32 != read_k);
                        // ... and only where it closes a region off the
                        // outside: across a loop hanging outside it leaves
                        // the entry (measured: lines from objects across a
                        // triangle off the network, four ways).
                        let closes = !objects || next.actor.and_then(|k| a.edges.get(k)).is_some_and(|e| e.vertices.iter().any(|v| v.faces != (0, 0) && (v.faces.0 == 1) != (v.faces.1 == 1)));
                        out.push(if met(&loops[l]) && !written && moved && closes { renamed(&loops[l]).unwrap_or((node, k)) } else { (node, k) });
                    }
                    for &(node, k) in &f.entries {
                        let to = a.outgoing.get(node as usize - 1).and_then(|o| o.get(k as usize)).copied().unwrap_or(0);
                        if let Some(l) = loop_of(node, to).filter(|l| !named.contains(l)) {
                            named.push(l);
                            // ... a met line ending on the drawn line's end,
                            // by the half-edge leaving that point past the
                            // met line (measured: a line drawn to a line's
                            // loose end, closing a region off the outside).
                            let end = new_line.last().copied().filter(|n| reput.first() == Some(n) || reput.last() == Some(n));
                            let past = end.and_then(|n| loops[l].iter().copied().find(|h| h.0 == n && !reput.windows(2).any(|w| (w[0], w[1]) == *h || (w[1], w[0]) == *h)));
                            let again = past.map(|h| (h.0, a.outgoing[h.0 as usize - 1].iter().position(|t| *t == h.1).unwrap_or(0) as i32)).or_else(|| renamed_by(&reput, reput_from_outside, &loops[l])).filter(|_| met_again(&loops[l]));
                            out.push(again.or_else(|| renamed(&loops[l]).filter(|_| met(&loops[l]))).unwrap_or((node, k)));
                        }
                    }
                    out
                });
                for &(node, k) in kept.as_ref().unwrap_or(&f.entries) {
                    w.write_bit_long(id_of(node));
                    w.write_bit_long(k);
                }
            }
            // The parcels: one over several faces counts once (PD01).
            let mut distinct: Vec<u64> = parcels.iter().copied().filter(|h| *h != 0).collect();
            distinct.sort_unstable();
            distinct.dedup();
            let p = if distinct.len() < parcels.len() { distinct.len() as i32 } else { p };
            // The counters and the parcels' numbers (measured: a parcel made
            // with the automatic counter at 12 is listed as 12).
            let (manual, auto) = next.counters.unwrap_or((1, p + 1));
            let numbers: Vec<i32> = if next.numbers.len() == p as usize { next.numbers.clone() } else { (1..=p).collect() };
            let listed = id_slot_order(&numbers, numbers.len()).into_iter().map(|i| numbers[i]);
            if next.companion.is_some() {
                // A siteless feature line's container ends as the siteless
                // alignments' companions do (FW02, FW03: `BL 0, 6 x {BL 1,
                // BL 100}, 6 x BL 0`).
                w.write_bit_long(0);
                for _ in 0..6 {
                    w.write_bit_long(1);
                    w.write_bit_long(100);
                }
                for _ in 0..6 {
                    w.write_bit_long(0);
                }
                return;
            }
            let words = if next.counter_words.len() == 10 { next.counter_words.clone() } else { vec![1; 10] };
            let tail = [if next.unstyled { 0 } else { next.styles.len() as i32 + 1 }, manual, auto].into_iter().chain(words).chain([p]).chain(listed);
            for v in tail.chain([0; 5]) {
                w.write_bit_long(v);
            }
        },
        Body { refs, strings },
    )?;
    if let Some(read) = read {
        let fields = |o: &ToolsetObject| o.main_stream().map(|(d, s, e)| (s..e).map(|i| d[i / 8] >> (7 - i % 8) & 1).collect::<Vec<u8>>());
        if object(doc, handle).is_some_and(|o| fields(o) == fields(&read) && o.typed_handles() == read.typed_handles()) {
            doc.objects.insert(handle, crate::objects::ObjectType::Civil(read));
        }
    }
    for (m, id) in members.iter().zip(&edge_ids) {
        if m.read.is_none() {
            doc.civil_session_edges.insert((handle.value(), *id));
        }
    }
    doc.civil_session_crossed.extend(crossed_now.into_iter().map(|id| (handle.value(), id)));
    Ok(arrangement)
}

/// The feature-style root record (`AECC_FEATURE_STYLE` owned by the
/// style tree's feature-styles node): the drawing's feature-line style
/// collection. The children sit in the record's references (soft
/// pointers) and their GUIDs in its text stream after the record's own
/// empty text; the body is the container's empty form and the fixed
/// closing (see `super::super::topology::style_root`). The inverse of
/// the reader ([`crate::classes::aec::civil::ToolsetObject::feature_style_root`]):
/// a root read from an application drawing re-encodes its main stream
/// bit for bit.
pub fn write_feature_style_root(doc: &mut CadDocument, handle: Handle, owner: Handle, root: &FeatureStyleRoot) -> Result<(), DxfError> {
    if root.reference_words.len() != root.children.len() || root.children.len() != root.guids.len() {
        return Err(invalid("the root's children, GUIDs and reference words disagree"));
    }
    let refs = root.children.iter().map(|c| soft_pointer(*c)).collect();
    let mut strings = vec![String::new()];
    strings.extend(root.guids.iter().cloned());
    put_object(doc, "AECC_FEATURE_STYLE", handle, owner, Vec::new(), |w| {
        w.write_bit_long(30);
        w.write_bit_long(root.reference_words.len() as i32);
        for &word in &root.reference_words {
            w.write_bit_long(word);
        }
        w.write_bit_long(0);
        w.write_bit_long(32);
        bits(w, "0111010");
        for v in [1, 0, 1, 0] {
            w.write_bit_long(v);
        }
        w.write_bit_long(0x8000_0001_u32 as i32);
        for v in [1, 0, 0, 1, 0, 2, 0] {
            w.write_bit_long(v);
        }
        w.write_bit_long(0);
        for _ in 0..3 {
            for v in [1, 100] {
                w.write_bit_long(v);
            }
        }
        for _ in 0..6 {
            w.write_bit_long(1);
        }
        for _ in 0..6 {
            w.write_bit_long(0);
        }
    }, Body { refs, strings })
}

/// The numbering after parcels were numbered up to `last`: the parcels'
/// numbers, and the automatic counter past the last one taken.
fn count_parcels(next: &mut NextIds, owner: &[Option<(u64, i32)>], last: i32) {
    let mut seen: Vec<(u64, i32)> = owner.iter().skip(1).flatten().copied().collect();
    seen.sort_unstable();
    seen.dedup();
    next.numbers = seen.into_iter().map(|o| o.1).collect();
    if let Some((manual, auto)) = next.counters {
        next.counters = Some((manual, auto.max(last + 1)));
    }
}

/// The numbers of `parcels` (each once: a union covers several faces).
fn parcel_numbers(doc: &CadDocument, parcels: &[u64]) -> Vec<i32> {
    let mut distinct: Vec<u64> = parcels.iter().copied().filter(|h| *h != 0).collect();
    distinct.sort_unstable();
    distinct.dedup();
    distinct
        .iter()
        .filter_map(|h| match doc.get_entity(Handle::new(*h)) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.parcel_face().map(|f| f.0).or_else(|| a.parcel_entries().map(|(n, _)| n)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Whether member `i` of a graded site is lone: no grading keeps its edge
/// (its key and closing lists are empty) and no other member shares or
/// crosses its nodes.
fn lone(members: &[Member], next: &NextIds, i: usize) -> bool {
    let m = &members[i];
    let edge = next.edge_ids.get(i).copied();
    let kept = next.closing.iter().any(|(e, lists)| Some(*e) == edge && lists.iter().any(|l| !l.is_empty()));
    let nodes: Vec<i32> = m.ids.iter().map(|x| x.0).filter(|n| *n != 0).collect();
    let crossed = m.read.as_ref().is_some_and(|r| !r.inserted.is_empty());
    let shared = members.iter().enumerate().filter(|(k, _)| *k != i).any(|(_, o)| {
        o.ids.iter().any(|x| nodes.contains(&x.0)) || o.read.as_ref().is_some_and(|r| r.inserted.iter().any(|x| nodes.contains(&x.1)))
    });
    edge.is_some() && nodes.len() == m.ids.len() && !kept && !crossed && !shared
}

/// Refuses a change of a graded site's lines or parcels before anything
/// is written (see [`write_container_arranged`], which refuses it too).
fn ungraded(next: &NextIds) -> Result<(), DxfError> {
    if next.elements.is_some() {
        return Err(invalid("the site is graded: a change of its lines or parcels rebuilds its gradings, which is not written"));
    }
    Ok(())
}

/// What [`members_of`] reads of a site: its container, its members, the
/// parcels of its faces, its feature line style and its next ids.
type SiteMembers = (Handle, Vec<Member>, Vec<u64>, u64, NextIds);

/// A site's container, the members it lists and the parcels of its faces
/// (face 2 on), when the container is one this crate writes: writing it
/// from what is read gives back its record.
fn members_of(doc: &mut CadDocument, site: Handle) -> Result<SiteMembers, DxfError> {
    let refused = || invalid("the site is not one this crate writes");
    let Some(EntityType::Extended(x)) = doc.get_entity(site) else { return Err(invalid("site not found")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(refused()) };
    if a.dxf_name != "AECC_PARCEL" || a.face_name().is_none() || a.parcel_site().is_some() {
        return Err(invalid("the record is not a site"));
    }
    let container = Handle::new(a.typed_handles().get(5).map(|r| r.0).ok_or_else(refused)?);
    let o = object(doc, container).ok_or_else(refused)?.clone();
    let refs = o.typed_handles();
    let frame = o.container_frame().ok_or_else(refused)?;
    // A container without members lists its style alone, or nothing at
    // all on the site a drawing template brings (Corridor-5c's `Site`):
    // its feature lines then name their style, the drawing's default.
    let style = refs.last().map(|r| r.0).or_else(|| default_style_of(doc, KEY_FEATURE_LINE_STYLES)).ok_or_else(refused)?;
    let (edges, edge_flags, edge_ids, face_ids, mut next) = if refs.len() <= 1 {
        let next = NextIds { node: frame.next_node, key: frame.next_key, next_edge: frame.next_edge, next_face: frame.next_face, unstyled: refs.is_empty(), ..NextIds::default() };
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), next)
    } else {
        let t = o.topology().ok_or_else(refused)?;
        // Members without points leave the outside face without entries;
        // its flags (6, or none) are kept as read.
        let pointless = t.edges.iter().all(|e| e.is_empty());
        let edited = !pointless && t.outside_face_flags != 0 && t.outside_face_flags & 8 == 0;
        let outside = if pointless { t.outside_face_flags } else { 0 };
        // A node's half-edges: the segments of the runs it lies on.
        let degree = |id: i32| t.edges.iter().map(|e| e.windows(2).filter(|w| w[0].node != w[1].node && (w[0].node == id || w[1].node == id)).count()).sum::<usize>();
        let outside_entries = t.outside_entries.iter().map(|&(n, k)| (n, k, degree(n))).collect();
        let face_entries: Vec<(i32, Vec<(i32, i32)>)> = t.face_ids.iter().copied().zip(t.face_entries.iter().cloned()).collect();
        let face_rank = if doc.civil_session_edges.iter().any(|(c, _)| *c == container.value()) || doc.civil_session_faces.contains(&container.value()) {
            t.face_ids.clone()
        } else {
            let mut seen: Vec<i32> = Vec::new();
            for f in t.edges.iter().flatten().flat_map(|v| [v.faces.0, v.faces.1]).chain(t.face_ids.iter().copied()) {
                if t.face_ids.contains(&f) && !seen.contains(&f) {
                    seen.push(f);
                }
            }
            seen
        };
        let closing = t.edge_ids.iter().copied().zip(t.closing_lists).collect();
        (t.edges, t.edge_flags, t.edge_ids.clone(), t.face_ids, NextIds { vacant: t.vacant_slots, node_buckets: read_buckets(&t.node_order), edge_listed: t.edge_ids, node_listed: t.node_order.clone(), elements: None, closing, companion: None, node: t.next_node, key: t.next_key, edited, outside, styles: Vec::new(), gradings: Vec::new(), unstyled: false, outside_entries, face_entries, edge_ids: Vec::new(), next_edge: t.next_edge, attachments: t.attachments, attachment_next: t.attachment_next, counters: None, numbers: Vec::new(), head: 0, counter_words: Vec::new(), next_face: 0, actor: None, marks: Marks::Created, face_map: Vec::new(), face_next: (0, 0), face_keep: Vec::new(), face_read: Vec::new(), face_rank, drawn: None, split_faces: Vec::new(), split_kept: Vec::new() })
    };
    // The table's entries each keep a reference (elevation points and
    // attached lot lines alike), and an attached line's record two more
    // (to the container itself).
    let elevation_points = edges.iter().flatten().filter(|v| v.is_elevation_point()).count() + 3 * next.attachments.len();
    // A graded site's element list (its gradings' faces and groups) is
    // carried as read, with the references it keeps between the table's
    // and the members' (its faces' own copies of the lines are not
    // rewritten by an edit of a member).
    let graded = o.element_heads().is_some_and(|h| !h.is_empty());
    let elevation_points = if graded {
        if !next.attachments.is_empty() {
            return Err(invalid("the site is graded and its lot lines are attached; it is not written"));
        }
        let member = |h: u64| match doc.get_entity(Handle::new(h)) {
            Some(EntityType::Extended(x)) => matches!(&x.data, ExtendedEntityData::Civil(a) if matches!(a.dxf_name.as_str(), "AECC_ALIGNMENT" | "AECC_FEATURE_LINE" | "AECC_PARCEL_SEGMENT" | "AECC_PROFILE")),
            _ => false,
        };
        let at = (elevation_points..refs.len())
            .find(|&s| (0..edges.len()).all(|k| refs.get(s + 2 * k).is_some_and(|r| member(r.0)) && refs.get(s + 2 * k + 1).is_some_and(|r| r.0 == 0)))
            .ok_or_else(refused)?;
        let carried = refs[elevation_points..at].iter().map(|&(h, code)| Ref(if code == 4 { DwgReferenceType::SoftPointer } else { DwgReferenceType::HardPointer }, h)).collect();
        next.elements = Some((o.element_bits().ok_or_else(refused)?, carried, Vec::new()));
        at
    } else {
        elevation_points
    };
    let slots: Vec<u64> = refs.iter().skip(elevation_points).step_by(2).take(edges.len()).map(|r| r.0).collect();
    // The members in id order (the container lists them in hash order);
    // the ids need not run from 1 once members have left (a removed lot
    // line keeps the others' ids).
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_by_key(|i| edge_ids[*i]);
    next.edge_ids = order.iter().map(|i| edge_ids[*i]).collect();
    let handles: Vec<u64> = order.iter().map(|i| slots[*i]).collect();
    let edges: Vec<_> = order.iter().map(|i| edges[*i].clone()).collect();
    let edge_flags: Vec<i32> = order.iter().map(|i| edge_flags[*i]).collect();
    // The site and the parcels follow the members, by face: the site with
    // the outside face (1), each parcel with its face (2 on).
    let first_face = elevation_points + 2 * edges.len();
    let mut face_refs: Vec<(i32, u64)> = Vec::with_capacity(face_ids.len());
    for (k, f) in face_ids.iter().enumerate() {
        face_refs.push((*f, refs.get(first_face + 2 * k).map(|r| r.0).ok_or_else(refused)?));
        if let Some(&(g, _)) = refs.get(first_face + 2 * k + 1).filter(|r| r.0 != 0) {
            next.gradings.push((*f, g));
        }
    }
    next.styles = refs
        .get(first_face + 2 * face_ids.len()..refs.len().saturating_sub(1))
        .unwrap_or_default()
        .iter()
        .map(|&(h, code)| Ref(if code == 4 { DwgReferenceType::SoftPointer } else { DwgReferenceType::HardPointer }, h))
        .collect();
    if next.styles.iter().zip(refs.get(first_face + 2 * face_ids.len()..).unwrap_or_default()).any(|(r, x)| !matches!(x.1, 4 | 5) || r.1 != x.0) {
        return Err(refused());
    }
    next.head = frame.head;
    next.counter_words = frame.counter_words;
    // Without a style in the container its feature lines name theirs.
    next.unstyled = refs.len() == first_face + 2 * face_ids.len();
    let style = if next.unstyled && !handles.is_empty() {
        handles
            .iter()
            .find_map(|h| match doc.get_entity(Handle::new(*h)) {
                Some(EntityType::Extended(x)) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_FEATURE_LINE" => a.typed_handles().get(4).map(|r| r.0).filter(|s| *s != 0),
                    _ => None,
                },
                _ => None,
            })
            // Lines made without a style name none (a site and its lines
            // made through the application's object model): new lines
            // take the drawing's default.
            .or_else(|| default_style_of(doc, KEY_FEATURE_LINE_STYLES))
            .unwrap_or(0)
    } else {
        style
    };
    let dxf = |h: u64| match doc.get_entity(Handle::new(h)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.dxf_name.clone()),
            _ => None,
        },
        _ => None,
    };
    let members: Vec<Member> = edges
        .iter()
        .zip(&handles)
        .zip(&edge_flags)
        .map(|((run, h), &flags)| {
            // A closed edge (flag 1) is read with a copy of its first
            // vertex last.
            let closed = flags & 1 != 0;
            let kind = match dxf(*h).as_deref() {
                Some("AECC_ALIGNMENT") => MemberKind::Alignment,
                Some("AECC_FEATURE_LINE") => MemberKind::FeatureLine,
                Some("AECC_PARCEL_SEGMENT") => MemberKind::LotLine { closed },
                Some("AECC_PROFILE") => MemberKind::Profile,
                _ => return None,
            };
            let run = if closed { &run[..run.len() - 1] } else { &run[..] };
            // Nodes other members' crossings added are not the member's.
            let is_own = |v: &&crate::classes::aec::civil::TopologyVertex| v.flags & (0x400 | 2) != 0x400 || v.is_elevation_point();
            let own: Vec<_> = run.iter().filter(is_own).collect();
            // A member moved onto the site has no points: its alignment's
            // path stands in for it in the crossing checks.
            let shape = if run.is_empty() { alignment_path(doc, *h) } else { Vec::new() };
            // A point between others without the follow marks is one an edit
            // left so (see `ReadEdge::plain`).
            let plain = own.iter().enumerate().filter(|(k, v)| *k + 1 < own.len() && v.flags & 0x30 == 0 && v.flags & 0x400 == 0).map(|(k, _)| k).collect();
            let read = ReadEdge { flags, plain, inserted_z: run.iter().filter(|v| !is_own(v)).map(|v| v.z).collect(), points: own.iter().map(|v| v.flags).collect(), inserted: run.iter().filter(|v| !is_own(v)).map(|v| (v.point, v.node, v.flags)).collect(), shape };
            Some(Member {
                handle: *h,
                path: {
                    // An arc other members' crossings split is one arc of
                    // the member: its pieces' sweeps add up.
                    // An unsplit arc keeps its bulge as stored.
                    let bulge = |pieces: &[f64]| -> Option<f64> {
                        match pieces {
                            [] => None,
                            [g] => (*g != 0.0).then_some(*g),
                            _ => {
                                let sweep: f64 = pieces.iter().map(|g| 4.0 * g.atan()).sum();
                                (sweep != 0.0).then(|| (sweep / 4.0).tan())
                            }
                        }
                    };
                    let mut path: Vec<PathPoint> = Vec::new();
                    let mut pieces: Vec<f64> = Vec::new();
                    for (i, v) in run.iter().enumerate() {
                        if is_own(&v) {
                            if let Some(last) = path.last_mut() {
                                last.1 = bulge(&pieces);
                            }
                            path.push((v.point, None));
                            pieces.clear();
                        }
                        if i + 1 < run.len() || closed {
                            pieces.push(v.bulge);
                        }
                    }
                    if let Some(last) = path.last_mut() {
                        last.1 = if closed { bulge(&pieces) } else { None };
                    }
                    path
                },
                elevations: own.iter().map(|v| v.z).collect(),
                elevation_points: own.iter().map(|v| v.is_elevation_point()).collect(),
                kind,
                ids: own.iter().map(|v| (v.node, v.key)).collect(),
                read: Some(read),
                closed: closed && kind == MemberKind::FeatureLine,
            })
        })
        .collect::<Option<_>>()
        .ok_or_else(refused)?;
    // The faces' ids need not run from 1 (a feature line renumbers the
    // faces it meets: PD01's 1, 4, 5): each names the face the
    // arrangement gives it.
    let mut arrangement = arrangement_of(&members, next.outside).map_err(|e| invalid(&format!("the site is not one this crate writes: {e}")))?;
    // The faces keep the ids the record gives them where the replay
    // numbers them otherwise (a drawn line's skipped ids): each segment's
    // two faces as read name the replayed ones.
    let mut face_map: Vec<(i32, i32)> = Vec::new();
    for (run, edge) in edges.iter().zip(&arrangement.edges) {
        for (r, v) in run.iter().zip(&edge.vertices) {
            for (read, face) in [(r.faces.0, v.faces.0), (r.faces.1, v.faces.1)] {
                let replayed = arrangement.face_id(face);
                if read <= 0 || face <= 0 {
                    continue;
                }
                match face_map.iter().find(|(s, _)| *s == replayed) {
                    Some(&(_, known)) if known != read => return Err(refused()),
                    Some(_) => {}
                    None => face_map.push((replayed, read)),
                }
            }
        }
    }
    if face_map.iter().any(|(s, r)| s != r) {
        if let Some(t) = o.topology() {
            next.face_next = (arrangement.next_face, t.next_face);
        }
        next.face_map = face_map;
        next.number_faces(&mut arrangement);
    }
    let mut parcels: Vec<u64> = vec![0; face_ids.len().saturating_sub(1)];
    for (id, h) in face_refs {
        match arrangement.face_number(id) {
            Some(1) => {}
            Some(f) if (f as usize) <= face_ids.len() => parcels[f as usize - 2] = h,
            _ => return Err(refused()),
        }
    }
    next.counters = o.parcel_counters();
    next.numbers = parcel_numbers(doc, &parcels);
    let bits_of = |doc: &CadDocument| {
        let o = object(doc, container)?;
        o.main_stream().map(|(d, s, e)| (s..e).map(|i| d[i / 8] >> (7 - i % 8) & 1).collect::<Vec<u8>>())
    };
    if let Some(e) = next.elements.as_mut() {
        e.2.clone_from(&parcels);
    }
    let before = bits_of(doc);
    let rewritten = write_container(doc, container, site, &members, &parcels, style, next.clone());
    let faces = rewritten.as_ref().map_or(0, |a| a.faces.len());
    // Writing what was read gives back the record: bit for bit — or, on
    // the record's solved geometry, within the solved tolerances. A
    // crossing's resplit arcs go through tan and atan chains, and a
    // platform's libm rounds those ulps its own way (macOS refused its
    // own earlier writes there), so the bits alone are not the record's
    // identity.
    // A graded site's record is carried bit for bit (its gradings name
    // its faces), and its element list keeps its references where they
    // were.
    if rewritten.is_err()
        || parcels.len() != faces.saturating_sub(1)
        || (bits_of(doc) != before && (graded || !rewritten_as_read(doc, container, &o)))
        || (graded && object(doc, container).map(|x| x.typed_handles()).as_ref() != Some(&refs))
    {
        doc.objects.insert(container, crate::objects::ObjectType::Civil(o));
        return Err(refused());
    }
    Ok((container, members, parcels, style, next))
}

/// Whether the container now in the document reads as the topology the
/// record read before had: node and key ids, flags, counts and the
/// nodes' elevations exactly; the solved points within the shared
/// solved-point tolerance and the bulges within `1e-9` of their
/// magnitude — the resplit arcs go through tan and atan chains, and a
/// platform's libm rounds those ulps its own way.
fn rewritten_as_read(doc: &CadDocument, container: Handle, before: &ToolsetObject) -> bool {
    let Some(before) = before.topology() else { return false };
    let Some(after) = object(doc, container).and_then(|o| o.topology()) else { return false };
    before.next_node == after.next_node
        && before.next_key == after.next_key
        && before.outside_face_flags == after.outside_face_flags
        && before.edge_flags == after.edge_flags
        && before.edges.len() == after.edges.len()
        && before.edges.iter().zip(&after.edges).all(|(x, y)| {
            x.len() == y.len()
                && x.iter().zip(y).all(|(u, v)| {
                    u.flags == v.flags
                        && u.node == v.node
                        && u.key == v.key
                        && u.faces == v.faces
                        && u.z == v.z
                        && same_solved_point(u.point, v.point)
                        && (u.bulge - v.bulge).abs() <= 1e-9 * (1.0 + u.bulge.abs())
                })
        })
}

/// The container of the site `alignment` lies on (the container its
/// record names in place of a companion), `None` for a siteless one.
pub(super) fn site_container_of(doc: &CadDocument, alignment: Handle) -> Option<Handle> {
    let Some(EntityType::Extended(x)) = doc.get_entity(alignment) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    let container = Handle::new(a.typed_handles().get(1)?.0);
    let o = object(doc, container).filter(|o| o.dxf_name == "AECC_FEATURE_STYLE")?;
    match doc.get_entity(o.owner) {
        Some(EntityType::Extended(s)) => matches!(&s.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL").then_some(container),
        _ => None,
    }
}

/// Lists `profile` (a profile of an alignment on a site) in `container`,
/// the site's container, as a member without points, and returns its
/// edge id; a profile the container lists keeps its id. The container must
/// be one this crate writes.
pub(super) fn join_profile(doc: &mut CadDocument, container: Handle, profile: Handle) -> Result<i32, DxfError> {
    let site = object(doc, container).map(|o| o.owner).ok_or_else(|| invalid("the site's container is missing"))?;
    let (container, mut members, parcels, style, next) = members_of(doc, site)?;
    ungraded(&next)?;
    if let Some(i) = members.iter().position(|m| m.handle == profile.value()) {
        return Ok(member_edge_ids(&next, members.len())[i]);
    }
    // The profile record holds its edge id in one byte.
    if members.len() >= 255 {
        return Err(invalid("the site's container has too many members for a profile"));
    }
    members.push(Member { handle: profile.value(), path: Vec::new(), elevations: Vec::new(), elevation_points: Vec::new(), kind: MemberKind::Profile, ids: Vec::new(), read: None, closed: false });
    let id = *member_edge_ids(&next, members.len()).last().unwrap_or(&1);
    write_container(doc, container, site, &members, &parcels, style, next)?;
    Ok(id)
}

/// Adds an empty site named `name` with `description`. It takes the
/// drawing's default parcel style and default feature line style (the
/// default styles of the style tree's parcel and feature line style
/// collections, id 30; a drawing without them gets the default ones) and
/// joins the node of the sites, which a drawing without one gets (with no
/// label styles). The name may be empty: the application's own drawings
/// hold unnamed sites (Survey-4D: a site named "" described
/// "Administrator", its parcels and lot lines on it).
pub fn add_site(doc: &mut CadDocument, name: &str, description: &str) -> Result<Handle, DxfError> {
    let layer = doc.layers.get("0").map(|l| l.handle).ok_or_else(|| invalid("drawing has no layer 0"))?;
    let (node, mut list) = match root_node(doc, KEY_SITES) {
        Some(node) => (node, read_site_node(doc, node).ok_or_else(|| invalid("the node of sites cannot be read"))?),
        None => (doc.allocate_handle(), SiteNode { sites: Vec::new(), own: vec![hard_pointer(0); 3] }),
    };
    if list.sites.iter().any(|s| s.2.eq_ignore_ascii_case(name)) {
        return Err(invalid("a site of that name exists"));
    }
    ensure_site_styles(doc)?;
    let style = default_style_of(doc, KEY_PARCEL_STYLES).unwrap_or(0);
    let line_style = default_style_of(doc, KEY_FEATURE_LINE_STYLES).unwrap_or(0);
    let root = ensure_civil(doc)?;
    let tag = (FIRST_SITE_TAG..).find(|t| list.sites.iter().all(|s| s.0 as u32 != *t)).unwrap_or(FIRST_SITE_TAG);
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: "0".into(),
        layer_handle: Some(layer),
        ..EntityCommon::default()
    };
    let site = common.handle;
    let container = doc.allocate_handle();
    write_container(doc, container, site, &[], &[], line_style, NextIds::default())?;
    write_site(doc, common, tag, name, description, layer.value(), node, container, style)?;
    bucket_insert(&mut list.sites, (tag as i32, site.value(), name.to_string()), |s| s.0);
    let owner = object(doc, node).map_or(root, |o| o.owner);
    write_site_node(doc, node, owner, &list)?;
    if root_node(doc, KEY_SITES).is_none() {
        set_root_entry(doc, KEY_SITES, node)?;
    }
    Ok(site)
}

/// The solved path of an alignment record (its pieces' points, arcs as
/// chords), empty for another record.
fn alignment_path(doc: &CadDocument, alignment: u64) -> Vec<PathPoint> {
    let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(alignment)) else { return Vec::new() };
    let ExtendedEntityData::Civil(a) = &x.data else { return Vec::new() };
    let mut out: Vec<PathPoint> = Vec::new();
    for (_, _, points) in a.alignment_pieces_with_curvature() {
        let skip = usize::from(out.last().zip(points.first()).is_some_and(|(p, q)| p.0.distance(q) < 1e-9));
        out.extend(points.into_iter().skip(skip).map(|p| (p, None)));
    }
    out
}

/// Whether two solved paths cross or touch (arcs taken by their chords
/// and their middle points).
fn paths_meet(a: &[PathPoint], b: &[PathPoint]) -> bool {
    super::arrangement::paths_meet(a, b)
}

/// Adds an alignment like [`super::add_alignment_with_curves`] on `site`
/// instead of siteless: its edge joins the site's container. Like a lot
/// line it may cross and touch the site's lot lines and alignments (not
/// its feature lines; arcs included): they are split
/// where they meet and every face it closes or cuts off becomes a parcel
/// (see [`add_lot_line`]). The site must be one this crate writes.
pub fn add_alignment_on_site(doc: &mut CadDocument, site: Handle, name: &str, vertices: &[Vector2], curves: &[VertexCurve], layer: Option<&str>) -> Result<Handle, DxfError> {
    if vertices.len() < 2 || vertices.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) || vertices.windows(2).any(|w| w[0] == w[1]) {
        return Err(invalid("an alignment needs two or more distinct finite vertices"));
    }
    if curves.len() + 2 != vertices.len() {
        return Err(invalid("an alignment needs one curve per inner vertex"));
    }
    // A spanning arc replaces a segment, which the site's topology (one
    // member per segment) has no place for.
    if curves.iter().any(|c| c.spans()) {
        return Err(invalid("an alignment on a site cannot carry spanning arcs (write it siteless)"));
    }
    let elements = elements(vertices, curves);
    let path = solve(vertices, curves, &elements).ok_or_else(|| invalid("a curve has no turn or is not positive, or the curves do not fit on the lines"))?;
    if alignment_style(doc).is_none() {
        ensure_alignment_tree(doc)?;
    }
    let style = alignment_style(doc).ok_or_else(|| invalid("drawing has no alignment styles"))?;
    let elevations = vec![0.0; path.len()];
    let (alignment, _) = join_site(doc, site, path, &elevations, MemberKind::Alignment, true, layer, None, &LotLineOptions::default(), |doc, common, edge, container| write_alignment(doc, common, name, &elements, style, container.value(), edge, None, &[], &[], &[], &[], None))?;
    Ok(alignment)
}

/// The feature line record (`AECC_FEATURE_LINE`; its points are its edge
/// in the site's container):
///
/// ```text
/// BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04, 6 bits 010010,
/// 128 zero bits, BL 0, BL edge id, 7 bits 1101000, BS 0x04BE
/// references: soft pointer 0, the container twice (hard), soft pointer 0,
///   the feature line style (hard)
/// texts: "AeccImpFeatureLine", "", "", name
/// ```
// ponytail: the 128 zero bits and the 7-bit run are the same in every
// sample (WF01 to WF06); name them once a feature line varies them.
pub(super) fn write_feature_line(doc: &mut CadDocument, common: EntityCommon, name: &str, edge: i32, container: Handle, style: u64) -> Result<Handle, DxfError> {
    let refs = vec![soft_pointer(0), hard_pointer(container.value()), hard_pointer(container.value()), soft_pointer(0), hard_pointer(style)];
    let strings = vec!["AeccImpFeatureLine".to_string(), String::new(), String::new(), name.to_string()];
    put_entity(
        doc,
        "AECC_FEATURE_LINE",
        common,
        |w| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                w.write_bit_long(v);
            }
            bits(w, "010010");
            bits(w, &"0".repeat(128));
            w.write_bit_long(0);
            w.write_bit_long(edge);
            bits(w, "1101000");
            w.write_bit_short(VERSION);
        },
        Body { refs, strings },
    )
}

/// A point of a feature line: a PI or an elevation point (a point that
/// only sets an elevation between two PIs), with the bulge of the segment
/// that starts there (0 for a straight segment; positive counterclockwise,
/// the tangent of a quarter of the arc's angle, as a polyline stores it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeatureLineVertex {
    pub point: Vector3,
    pub bulge: f64,
    pub elevation_point: bool,
}

/// Whether each vertex of feature line `feature_line` (in the order of
/// [`feature_line_vertices`]) is a point a grading split it at (see
/// [`TopologyVertex::is_grading_break`](crate::classes::aec::civil::TopologyVertex::is_grading_break)).
pub fn feature_line_breaks(doc: &CadDocument, feature_line: Handle) -> Option<Vec<bool>> {
    let Some(EntityType::Extended(x)) = doc.get_entity(feature_line) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    let Some(crate::objects::ObjectType::Civil(o)) = doc.objects.get(&Handle::new(a.feature_line_container()?)) else { return None };
    let topology = o.feature_line_topology()?;
    let index = topology.edge_ids.iter().position(|id| Some(*id) == a.feature_line_edge())?;
    Some(topology.edges[index].iter().map(|v| v.is_grading_break()).collect())
}

/// A grading of a site, as its container keeps it: the grading
/// (`AECC_GRADING`), its cut and fill styles (the fill style 0 when the
/// grading has one style) and the ids of the site edges its face was built
/// from: its daylight line, its footprint and the projection lines at its
/// start and end (0: none).
///
/// Measured on a pad graded on four sides and on the tutorial's
/// Grading-8: the container's references list one run per grading, in
/// the order of the gradings' groups in its element list: cut style, fill
/// style or null, grading group, grading. A face names its edges in its
/// head (see [`crate::classes::aec::civil::ElementHead`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteGrading {
    pub grading: Handle,
    pub cut_style: Handle,
    pub fill_style: Handle,
    pub daylight_edge: i32,
    pub footprint_edge: i32,
    pub start_edge: i32,
    pub end_edge: i32,
}

/// The gradings site container `container` lists, each as its grading
/// (null for an erased one's block), cut style and fill style (null:
/// none), read from the container's references alone (see
/// [`SiteGrading`]): it holds when the container's elements do not read.
pub fn site_grading_styles(doc: &CadDocument, container: Handle) -> Vec<[u64; 3]> {
    let Some(crate::objects::ObjectType::Civil(o)) = doc.objects.get(&container) else { return Vec::new() };
    let is = |h: u64, name: &str| match doc.objects.get(&Handle::new(h)) {
        Some(crate::objects::ObjectType::Civil(a)) => a.dxf_name == name,
        _ => false,
    };
    let grading = |h: u64| matches!(doc.get_entity(Handle::new(h)), Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING"));
    o.decode()
        .handles
        .windows(4)
        // A group whose grading was erased keeps its block, its grading null.
        .filter(|w| is(w[0], "AECC_GRADING_STYLE") && (w[1] == 0 || is(w[1], "AECC_GRADING_STYLE")) && is(w[2], "AECC_GRADING_GROUP") && (w[3] == 0 || grading(w[3])))
        .map(|w| [w[3], w[0], w[1]])
        .collect()
}

/// The gradings site container `container` keeps (see [`SiteGrading`]);
/// empty when it keeps none or its elements cannot be read.
pub fn site_gradings(doc: &CadDocument, container: Handle) -> Vec<SiteGrading> {
    grading_faces(doc, container)
        .into_iter()
        .filter_map(|(head, faces)| {
            // A grading split into faces (cut and fill, measured on a
            // grading to a surface) keeps its start projection on its first
            // face, its end projection on its last.
            let face = faces.first()?;
            let word = |i: usize| faces.iter().map(|f| f.words[i]).find(|w| *w != 0).unwrap_or(0);
            Some(SiteGrading { daylight_edge: face.words[2], footprint_edge: face.words[3], start_edge: word(4), end_edge: word(5), ..head })
        })
        .collect()
}

/// Every face of the gradings site container `container` keeps, each as
/// a [`SiteGrading`] with the edges that face names, in the order of the
/// container's element list. A grading whose daylight line runs into
/// another grading's keeps a face for each piece (measured: one graded
/// across a pad's daylight line, v2: three faces, its first with its start
/// projection, its last on the pad's daylight line with its end
/// projection); see [`site_gradings`] for one per grading.
pub fn site_grading_faces(doc: &CadDocument, container: Handle) -> Vec<SiteGrading> {
    grading_faces(doc, container)
        .into_iter()
        .flat_map(|(head, faces)| {
            faces.into_iter().map(move |f| SiteGrading {
                daylight_edge: f.words[2],
                footprint_edge: f.words[3],
                start_edge: f.words[4],
                end_edge: f.words[5],
                ..head
            })
        })
        .collect()
}

/// `grading`'s first face in the gradings site container `container`:
/// its footprint edge and its opening key (the face's first word), `None`
/// when the container does not list the grading.
pub(super) fn grading_face_key(doc: &CadDocument, container: Handle, grading: Handle) -> Option<(i32, i32)> {
    let (_, faces) = grading_faces(doc, container).into_iter().find(|(g, _)| g.grading == grading)?;
    faces.first().map(|f| (f.words[3], f.words[0]))
}

/// Each grading of a site (its edges left 0) with its faces' heads.
fn grading_faces(doc: &CadDocument, container: Handle) -> Vec<(SiteGrading, Vec<crate::classes::aec::civil::ElementHead>)> {
    let Some(crate::objects::ObjectType::Civil(o)) = doc.objects.get(&container) else { return Vec::new() };
    let Some(heads) = o.element_heads() else { return Vec::new() };
    let runs = site_grading_styles(doc, container);
    let groups: Vec<_> = heads.iter().filter(|h| h.kind == 2 && h.word != 0x100).collect();
    // An erased grading's block keeps a group of its own, or (measured: the
    // first grading of a site erased, s0) a `0x100` group: there the block
    // has no group in the list above, and pairing it would give each later
    // grading the group of the one before it.
    let runs: Vec<[u64; 3]> = match groups.len() == runs.len() {
        true => runs,
        false => runs.into_iter().filter(|[g, _, _]| *g != 0).collect(),
    };
    groups
        .into_iter()
        .zip(runs)
        .filter(|(_, [g, _, _])| *g != 0)
        .map(|(group, [g, cut, fill])| {
            let faces = heads.iter().filter(|h| h.kind == 1 && h.parent == group.id).cloned().collect();
            let grading = SiteGrading { grading: Handle::new(g), cut_style: Handle::new(cut), fill_style: Handle::new(fill), daylight_edge: 0, footprint_edge: 0, start_edge: 0, end_edge: 0 };
            (grading, faces)
        })
        .collect()
}

/// The faces a site grading keeps in its container, each as the rings
/// of 3D points bounding it: of the faces beside its daylight line, the
/// ones whose every boundary segment lies on the grading's own edges (its
/// daylight line, footprint and end projections; see [`SiteGrading`]) or
/// between two such faces. An infill's (a grading naming no edge): the
/// face it fills.
/// Read from the container's
/// topology, so it holds for any form a grading takes, the ones
/// [`super::grade_to_distance_of`] does not read too. `None` when the
/// record is no site's grading or its container's topology cannot be
/// read.
/// A ring is its nodes in order, the first again at its end, each with the
/// bulge (`tan(sweep / 4)`, positive to the left) of the segment that
/// starts there as the topology keeps it, 0 for a straight one. The caller
/// cuts an arc into points.
// ponytail: a face beside the daylight line that also meets another
// record's edge (other than lying on one of its own) is left out; walk
// the face elements if those faces need to reach a surface.
pub fn grading_face_rings(doc: &CadDocument, grading: Handle) -> Option<Vec<FaceRing>> {
    let (container, site) = doc.objects.iter().filter(|(_, o)| matches!(o, crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE")).find_map(|(h, _)| {
        site_gradings(doc, *h).into_iter().find(|x| x.grading == grading).map(|x| (*h, x))
    })?;
    let Some(crate::objects::ObjectType::Civil(o)) = doc.objects.get(&container) else { return None };
    let t = o.topology()?;
    let own: Vec<i32> = [site.daylight_edge, site.footprint_edge, site.start_edge, site.end_edge].into_iter().filter(|e| *e != 0).collect();
    // An infill names no edge: it fills the face its record names.
    let filled = own.is_empty();
    // Every segment: its edge, its end nodes and points, its two faces.
    let mut segments = Vec::new();
    for (k, edge) in t.edges.iter().enumerate() {
        let id = t.edge_ids.get(k).copied().unwrap_or(0);
        for w in edge.windows(2) {
            let point = |v: &crate::classes::aec::civil::TopologyVertex| [v.point.x, v.point.y, v.z];
            segments.push((id, (w[0].node, point(&w[0])), (w[1].node, point(&w[1])), w[0].faces, w[0].bulge));
        }
    }
    type Segment = (i32, FaceNode, FaceNode, (i32, i32), f64);
    let on = |f: i32, s: &Segment| f != 0 && (s.3 .0 == f || s.3 .1 == f);
    // The faces beside its daylight line (a grading whose daylight line
    // collapsed keeps none: beside its end projections).
    let seeds: Vec<i32> = match site.daylight_edge {
        0 => [site.start_edge, site.end_edge].into_iter().filter(|e| *e != 0).collect(),
        d => vec![d],
    };
    let mut faces: Vec<i32> = match filled {
        true => super::grading_entity::grading_faces(doc, grading)?.into_iter().map(i32::from).collect(),
        false => segments.iter().filter(|s| seeds.contains(&s.0)).flat_map(|s| [s.3 .0, s.3 .1]).filter(|f| *f > 1).collect(),
    };
    faces.sort_unstable();
    faces.dedup();
    let mut rings = Vec::new();
    // A segment between two faces beside the daylight line (the zero
    // length projection splitting a face into cut and fill, measured on a
    // grading to a surface) bounds its faces too.
    // So does another record's segment lying on one of its own (measured:
    // a grading inside a closed footprint, its start projection along the
    // footprint, s1).
    let doubled = |s: &Segment| segments.iter().any(|o| own.contains(&o.0) && ((o.1 .0, o.2 .0) == (s.1 .0, s.2 .0) || (o.1 .0, o.2 .0) == (s.2 .0, s.1 .0)));
    let kept = |s: &Segment| own.contains(&s.0) || (faces.contains(&s.3 .0) && faces.contains(&s.3 .1)) || doubled(s);
    // A grading without a daylight line between both its end projections
    // (measured: one graded onto another feature line, its far side that
    // line's edge) keeps the face between them, whatever else bounds it.
    let between = |f: i32| site.daylight_edge == 0 && seeds.len() == 2 && seeds.iter().all(|e| segments.iter().any(|s| s.0 == *e && on(f, s)));
    for f in faces.iter().copied().filter(|f| filled || between(*f) || segments.iter().filter(|s| on(*f, s)).all(kept)) {
        // Each segment run with the face on its same side, so a node many
        // segments meet at (a zero length projection's) is left the right
        // way.
        let mut sides: Vec<(FaceNode, FaceNode, f64)> = Vec::new();
        for side in segments.iter().filter(|s| on(f, s)).map(|s| if s.3 .0 == f { (s.1, s.2, s.4) } else { (s.2, s.1, -s.4) }) {
            // A segment lying on another is one side.
            if !sides.iter().any(|t| (t.0 .0, t.1 .0) == (side.0 .0, side.1 .0)) {
                sides.push(side);
            }
        }
        // A line inside the face it fills (the face on both its sides) is
        // walked there and back, so the ring goes round it.
        if filled {
            sides.extend(segments.iter().filter(|s| s.3 == (f, f)).map(|s| (s.2, s.1, -s.4)));
        }
        rings.extend(joined(sides));
    }
    Some(rings)
}

/// A node of a face's boundary and its point.
type FaceNode = (i32, [f64; 3]);

/// A face ring of [`grading_face_rings`]: its nodes, each with the bulge of
/// the segment that starts there.
type FaceRing = Vec<([f64; 3], f64)>;

/// The rings `sides` make, end to start by their nodes: each side from a
/// node to a node with its bulge, each ring's nodes with the bulge of the
/// side that starts there.
fn joined(mut sides: Vec<(FaceNode, FaceNode, f64)>) -> Vec<Vec<([f64; 3], f64)>> {
    let mut rings = Vec::new();
    while let Some((a, b, bulge)) = sides.pop() {
        let mut ring = vec![(a.1, bulge)];
        let mut end = b;
        while end.0 != a.0 {
            let Some(i) = sides.iter().position(|(p, _, _)| p.0 == end.0) else { break };
            let (_, q, bulge) = sides.swap_remove(i);
            ring.push((end.1, bulge));
            end = q;
        }
        ring.push((end.1, 0.0));
        rings.push(ring);
    }
    rings
}

/// The vertices of a Civil 3D feature line: the points of its edge in
/// its site container's [`Topology`](crate::classes::aec::civil::Topology) —
/// the PIs and elevation points with their elevations and the bulge of
/// the segment starting at each (see [`FeatureLineVertex`]). `None` when
/// the record is not a feature line, its site container or its edge
/// cannot be read, or the container keeps no edge with its id.
pub fn feature_line_vertices(doc: &CadDocument, feature_line: Handle) -> Option<Vec<FeatureLineVertex>> {
    let Some(EntityType::Extended(x)) = doc.get_entity(feature_line) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    let container = Handle::new(a.feature_line_container()?);
    let o = match doc.objects.get(&container) {
        Some(crate::objects::ObjectType::Civil(o)) => o,
        _ => return None,
    };
    let topology = o.feature_line_topology()?;
    let edge = a.feature_line_edge()?;
    let index = topology.edge_ids.iter().position(|id| *id == edge)?;
    Some(topology.edges[index].iter().map(|v| FeatureLineVertex {
        point: Vector3::new(v.point.x, v.point.y, v.z),
        bulge: v.bulge,
        elevation_point: v.is_elevation_point(),
    }).collect())
}

/// The vertices of a corridor-generated feature line
/// (`AECC_AUTO_FEATURE_LINE`): the points of the edge it names in its
/// corridor-target site container — the PIs with their elevations and
/// the bulge of the segment starting at each (see [`FeatureLineVertex`];
/// the corridor edge is arc + 3 tangents over 5 nodes, the arc's bulge
/// on its first vertex), read through the container's topology as
/// [`feature_line_vertices`] does
/// ([`crate::classes::aec::civil::ToolsetObject::corridor_edge_vertices`]). `None` when the
/// record is not an auto feature line, its container or edge cannot be
/// read, or the container keeps no edge with its id.
pub fn auto_feature_line_vertices(doc: &CadDocument, feature_line: Handle) -> Option<Vec<FeatureLineVertex>> {
    let Some(EntityType::Extended(x)) = doc.get_entity(feature_line) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    let container = Handle::new(a.auto_feature_line_container()?);
    let edge = a.auto_feature_line_edge()?;
    let o = match doc.objects.get(&container) {
        Some(crate::objects::ObjectType::Civil(o)) => o,
        _ => return None,
    };
    Some(o.corridor_edge_vertices(edge)?.iter().map(|v| FeatureLineVertex {
        point: Vector3::new(v.point.x, v.point.y, v.z),
        bulge: v.bulge,
        elevation_point: v.is_elevation_point(),
    }).collect())
}

/// The vertices of a corridor feature line
/// (`AECC_AUTO_CORRIDOR_FEATURE_LINE`): the points of the edge it names
/// in its site container — the PIs with their elevations and bulges,
/// as [`FeatureLineVertex`]s. `None` when the container, the topology
/// or the edge cannot be read.
pub fn auto_corridor_feature_line_vertices(doc: &CadDocument, feature_line: Handle) -> Option<Vec<FeatureLineVertex>> {
    let Some(EntityType::Extended(x)) = doc.get_entity(feature_line) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    let container = Handle::new(a.auto_corridor_feature_line_container()?);
    let edge = a.auto_corridor_feature_line_edge()?;
    let o = match doc.objects.get(&container) {
        Some(crate::objects::ObjectType::Civil(o)) => o,
        _ => return None,
    };
    Some(o.corridor_edge_vertices(edge)?.iter().map(|v| FeatureLineVertex {
        point: Vector3::new(v.point.x, v.point.y, v.z),
        bulge: v.bulge,
        elevation_point: v.is_elevation_point(),
    }).collect())
}

/// Label property of a parcel style's name (the style name token in its
/// name template, `<[167804933(...)]>`).
pub const PARCEL_STYLE_NAME: u32 = 167_804_933;
/// Label property of a parcel's number (the number token in a parcel
/// style's name template, `<[16809985(...)]>`).
pub const PARCEL_NUMBER: u32 = 16_809_985;

/// Formatting option of a name template's style token: show the style's
/// name in upper case (`Parcel-2C.dwg`: "Road (Local)" reads as
/// "ROAD (LOCAL)"; 2449 keeps it as written — "Standard : 1").
const NAME_UPPER_CASE: u32 = 2450;

/// The name of a Civil 3D parcel: the string its record stores, or, when
/// the record stores none (2027 samples: `Parcel-2C.dwg`'s parcels name
/// empty where the application reads "ROAD (LOCAL): 100"), its style's
/// name template evaluated — the style's own name (upper case when the
/// template's style token asks for it) and the parcel's number. `None`
/// when the record is not a parcel, or the template, the style's name or
/// the number cannot be read (a style without a name of its own — this
/// crate's default parcel style — evaluates to no name, as the
/// application keeps no name for it in the record either).
pub fn parcel_name(doc: &CadDocument, parcel: Handle) -> Option<String> {
    let Some(EntityType::Extended(x)) = doc.get_entity(parcel) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    // A record that stores its name (the application's older form,
    // `Labels-Parcels.dwg` "Road : 9") reads it directly.
    let (stored, _) = a.face_name().unwrap_or_default();
    if !stored.is_empty() {
        return Some(stored);
    }
    let style = Handle::new(a.parcel_style()?);
    let o = match doc.objects.get(&style) {
        Some(crate::objects::ObjectType::Civil(o)) if o.dxf_name == "AECC_PARCEL_STYLE" => o,
        _ => return None,
    };
    let strings = o.decode().strings;
    let template_at = strings.iter().position(|s| s.contains("<["))?;
    let style_name = strings[..template_at].iter().find(|s| !s.is_empty())?;
    // A parcel union keeps its number with its parts.
    let number = a.parcel_face().map(|f| f.0).or_else(|| a.parcel_entries().map(|(n, _)| n))?;
    let mut name = String::new();
    for part in super::super::labels::parse_format(&strings[template_at]) {
        match part {
            super::super::labels::LabelPart::Text(text) => name.push_str(&text),
            super::super::labels::LabelPart::NewLine => name.push('\n'),
            super::super::labels::LabelPart::Field { property, options } => match property {
                PARCEL_STYLE_NAME => {
                    name.push_str(&if options.contains(&NAME_UPPER_CASE) { style_name.to_ascii_uppercase() } else { style_name.clone() });
                }
                PARCEL_NUMBER => name.push_str(&number.to_string()),
                _ => return None,
            },
        }
    }
    (!name.is_empty()).then_some(name)
}

/// Adds a feature line through `points` (x, y, elevation; straight
/// segments, every point a PI) on `site`; see [`add_feature_line_vertices`].
pub fn add_feature_line(doc: &mut CadDocument, site: Handle, name: &str, points: &[Vector3], layer: Option<&str>) -> Result<Handle, DxfError> {
    let vertices: Vec<FeatureLineVertex> = points.iter().map(|&point| FeatureLineVertex { point, bulge: 0.0, elevation_point: false }).collect();
    add_feature_line_vertices(doc, site, name, &vertices, layer)
}

/// Adds a feature line through `vertices` on `site`: its edge joins the
/// site's container, split where it crosses or touches the site's other
/// members (straight segments; a crossing takes the new line's elevation
/// there), and the site must be one this crate writes. The ends are PIs; an elevation point on an arc splits it, so
/// the bulges on its two sides are those of the two parts. It takes the
/// feature line style the site's container uses.
pub fn add_feature_line_vertices(doc: &mut CadDocument, site: Handle, name: &str, vertices: &[FeatureLineVertex], layer: Option<&str>) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("a feature line needs a name"));
    }
    add_feature_line_on(doc, site, name, vertices, false, layer, FeatureLineStyle::Container, Marks::Created)
}

/// The feature line style a written feature line refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureLineStyle {
    /// The default feature line style its site's container lists.
    Container,
    /// None (the application's Create Feature Lines with its Style box
    /// cleared: the record's style reference is null).
    None,
    /// This feature line style (`AECC_FEATURELINE_STYLE`).
    Style(Handle),
}

/// Adds a feature line through `vertices` on `site`, or without a site
/// (`None`, the application's `<None>`), named `name` (empty: no name, as
/// the application leaves a feature line created with its Name box
/// cleared) and referring to `style`.
///
/// A siteless feature line gets a container of its own under the node of
/// the siteless companions, as the application gives each (FW02, FW03,
/// `r1`'s three lines from objects): a site container's form with the
/// companion's text id first, no site and no style list, and the
/// companions' tail; the node lists it by its 32-digit name. A
/// [`FeatureLineStyle::Container`] style is the drawing's first feature
/// line style there.
pub fn add_feature_line_with(doc: &mut CadDocument, site: Option<Handle>, name: &str, vertices: &[FeatureLineVertex], layer: Option<&str>, style: FeatureLineStyle) -> Result<Handle, DxfError> {
    add_feature_line_closing(doc, site, name, vertices, false, layer, style)
}

/// [`add_feature_line_with`] for a closed feature line: the last vertex's
/// bulge is the closing segment's, and the line's edge carries flag 1
/// with its first point repeated last (measured: a closed line made in
/// the template's `Site` and one without a site, its last PI flagged
/// 0x22 and the repeated first 0x32). A closed line in a site closes a
/// region of it, which takes a grading as any region a feature line
/// closes; without a site the region takes none.
pub fn add_closed_feature_line(doc: &mut CadDocument, site: Option<Handle>, name: &str, vertices: &[FeatureLineVertex], layer: Option<&str>, style: FeatureLineStyle) -> Result<Handle, DxfError> {
    if vertices.len() < 3 {
        return Err(invalid("a closed feature line needs three or more points"));
    }
    add_feature_line_closing(doc, site, name, vertices, true, layer, style)
}

/// Whether a feature line is closed: its edge's flag 1. `None` when the
/// record is not a feature line or its edge cannot be read.
pub fn feature_line_closed(doc: &CadDocument, feature_line: Handle) -> Option<bool> {
    let Some(EntityType::Extended(x)) = doc.get_entity(feature_line) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    if a.dxf_name != "AECC_FEATURE_LINE" {
        return None;
    }
    let container = Handle::new(a.typed_handles().get(1)?.0);
    let topology = object(doc, container)?.feature_line_topology()?;
    let edge = a.feature_line_edge()?;
    let index = topology.edge_ids.iter().position(|id| *id == edge)?;
    Some(topology.edge_flags[index] & 1 != 0)
}

/// How a feature line came to be: the marks and ids the application
/// leaves on the site differ by command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FeatureLineOrigin {
    /// Made by the object model from a 3D polyline (what the other
    /// `add_feature_line` functions write).
    #[default]
    Created,
    /// Drawn point by point (DRAWFEATURELINE): the vertices in the order
    /// placed, each elevation as the command gave it.
    Drawn,
    /// Made from drawn objects (Create Feature Lines).
    FromObjects,
}

/// [`add_feature_line_with`] or [`add_closed_feature_line`] for a line
/// that came to be as `origin` says (without a site the origin changes
/// nothing).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the line it writes")]
pub fn add_feature_line_from(doc: &mut CadDocument, site: Option<Handle>, name: &str, vertices: &[FeatureLineVertex], closed: bool, layer: Option<&str>, style: FeatureLineStyle, origin: FeatureLineOrigin) -> Result<Handle, DxfError> {
    if closed && vertices.len() < 3 {
        return Err(invalid("a closed feature line needs three or more points"));
    }
    let marks = match origin {
        FeatureLineOrigin::Created => Marks::Created,
        FeatureLineOrigin::Drawn => Marks::Drawn,
        FeatureLineOrigin::FromObjects => Marks::FromObjects,
    };
    match site {
        Some(site) => add_feature_line_on(doc, site, name, vertices, closed, layer, style, marks),
        None => add_feature_line_closing(doc, None, name, vertices, closed, layer, style),
    }
}

fn add_feature_line_closing(doc: &mut CadDocument, site: Option<Handle>, name: &str, vertices: &[FeatureLineVertex], closed: bool, layer: Option<&str>, style: FeatureLineStyle) -> Result<Handle, DxfError> {
    if let Some(site) = site {
        return add_feature_line_on(doc, site, name, vertices, closed, layer, style, Marks::Created);
    }
    check_feature_line(vertices)?;
    let n = vertices.len();
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if super::alignment::companion_node(doc).is_none() {
        ensure_alignment_tree(doc)?;
    }
    let node = super::alignment::companion_node(doc).ok_or_else(|| invalid("drawing has no node for siteless feature lines"))?;
    let used = read_node(doc, node).ok_or_else(|| invalid("feature style node cannot be read"))?;
    let first = super::alignment::FIRST_COMPANION_TAG;
    let tag = (first..).find(|t| used.children.iter().all(|c| c.0 as u32 != *t)).unwrap_or(first);
    let style = match style {
        FeatureLineStyle::Container => first_feature_line_style(doc).unwrap_or(0),
        FeatureLineStyle::None => 0,
        FeatureLineStyle::Style(h) => h.value(),
    };
    // The application writes the container first, then the line (FW02:
    // 72BE, 72BF).
    let container = doc.allocate_handle();
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let label = super::alignment::new_name(container.value());
    let path: Vec<PathPoint> = vertices.iter().enumerate().map(|(i, v)| (Vector2::new(v.point.x, v.point.y), Some(v.bulge).filter(|b| *b != 0.0 && (i + 1 < n || closed)))).collect();
    let members = vec![Member {
        handle: common.handle.value(),
        path,
        elevations: vertices.iter().map(|v| v.point.z).collect(),
        elevation_points: vertices.iter().map(|v| v.elevation_point).collect(),
        kind: MemberKind::FeatureLine,
        ids: Vec::new(),
        read: None, closed,
    }];
    let next = NextIds { companion: Some((tag, label.clone())), ..NextIds::default() };
    write_container(doc, container, node, &members, &[], 0, next)?;
    add_node_child(doc, node, tag as i32, container, &label)?;
    write_feature_line(doc, common, name, 1, container, style)
}

/// The drawing's first feature line style (`AECC_FEATURELINE_STYLE`).
fn first_feature_line_style(doc: &CadDocument) -> Option<u64> {
    doc.objects.values().find_map(|o| match o {
        crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURELINE_STYLE" => Some(a.handle.value()),
        _ => None,
    })
}

/// The point rules every written feature line keeps.
fn check_feature_line(vertices: &[FeatureLineVertex]) -> Result<(), DxfError> {
    let n = vertices.len();
    if n < 2 || vertices.iter().any(|v| !v.point.x.is_finite() || !v.point.y.is_finite() || !v.point.z.is_finite() || !v.bulge.is_finite()) || vertices.windows(2).any(|w| w[0].point.x == w[1].point.x && w[0].point.y == w[1].point.y) {
        return Err(invalid("a feature line needs two or more finite points, apart in plan"));
    }
    if vertices[0].elevation_point || vertices[n - 1].elevation_point {
        return Err(invalid("the ends of a feature line are PIs"));
    }
    Ok(())
}

#[expect(clippy::too_many_arguments, reason = "one argument per field of the line it writes")]
fn add_feature_line_on(doc: &mut CadDocument, site: Handle, name: &str, vertices: &[FeatureLineVertex], closed: bool, layer: Option<&str>, style: FeatureLineStyle, marks: Marks) -> Result<Handle, DxfError> {
    let n = vertices.len();
    if n < 2 || vertices.iter().any(|v| !v.point.x.is_finite() || !v.point.y.is_finite() || !v.point.z.is_finite() || !v.bulge.is_finite()) || vertices.windows(2).any(|w| w[0].point.x == w[1].point.x && w[0].point.y == w[1].point.y) {
        return Err(invalid("a feature line needs two or more finite points, apart in plan"));
    }
    if vertices[0].elevation_point || vertices[n - 1].elevation_point {
        return Err(invalid("the ends of a feature line are PIs"));
    }
    let path: Vec<PathPoint> = vertices.iter().enumerate().map(|(i, v)| (Vector2::new(v.point.x, v.point.y), Some(v.bulge).filter(|b| *b != 0.0 && (i + 1 < n || closed)))).collect();
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let (container, mut members, parcels, line_style, mut next) = members_of(doc, site)?;
    ungraded(&next)?;
    let chosen = match style {
        FeatureLineStyle::Container => line_style,
        FeatureLineStyle::None => 0,
        FeatureLineStyle::Style(h) => h.value(),
    };
    let arrange = |members: &[Member], next: &NextIds| {
        let inputs = member_inputs(members);
        if inputs.is_empty() {
            Ok(None)
        } else {
            build_keeping(&inputs, &next.face_keep, &next.face_read).map(|mut a| {
                next.number_faces(&mut a);
                Some(a)
            }).map_err(invalid)
        }
    };
    let before = arrange(&members, &next)?;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    members.push(Member {
        handle: common.handle.value(),
        path,
        elevations: vertices.iter().map(|v| v.point.z).collect(),
        elevation_points: vertices.iter().map(|v| v.elevation_point).collect(),
        kind: MemberKind::FeatureLine,
        ids: Vec::new(),
        read: None, closed,
    });
    next.actor = Some(members.len() - 1);
    next.marks = marks;
    if marks == Marks::Drawn {
        if next.face_map.is_empty() {
            let from = arrangement_of(&members[..members.len() - 1], next.outside)?.next_face;
            next.face_next = (from, from);
        }
        next.drawn = Some(drawn_numbering(&members, next.outside)?);
        // The met line's crossings become new nodes (see [`drawn_numbering`]),
        // and its point the line starts or ends on takes the line's elevation
        // there (measured: a line from a line's end at 7 drawn at 0 both
        // ways, the end and the crossing before it at 0).
        if let Some((o, at_end)) = next.drawn.as_ref().and_then(|d| d.met) {
            let k = members.len() - 1;
            let at = if at_end { members[k].path.len() - 1 } else { 0 };
            let (p, z) = (members[k].path[at].0, members[k].elevations[at]);
            let near = |q: Vector2| (q - p).length() <= 1e-9 * (1.0 + p.x.abs().max(p.y.abs()));
            if let Some(i) = members[o].path.iter().position(|q| near(q.0)) {
                members[o].elevations[i] = z;
            }
            let a = arrangement_of(&members, next.outside)?;
            let at: Vec<Vector2> = crossings_on(&a, o).into_iter().map(|i| a.nodes[i].0).collect();
            for m in members.iter_mut() {
                if let Some(r) = m.read.as_mut() {
                    let keep: Vec<bool> = r.inserted.iter().map(|x| !at.iter().any(|q| q.distance(&x.0) <= 1e-9)).collect();
                    let mut k = keep.iter();
                    r.inserted.retain(|_| *k.next().unwrap_or(&true));
                    let mut k = keep.iter();
                    r.inserted_z.retain(|_| *k.next().unwrap_or(&true));
                }
            }
        }
    }
    let new_id = *member_edge_ids(&next, members.len()).last().unwrap_or(&1);
    // A feature line that splits a parcel's face leaves the parcel over
    // the parts (PD01, PD05, PD06, PD09: one parcel over two faces; PD08:
    // over four). One that closes a region outside every parcel makes the
    // application add a grading of that face (FX04, FX07; acadrust#1012:
    // the lens a line crossing an arc twice closes, the grading at
    // (5, -2, 1) inside it), and so does each new part of a face no parcel
    // covers that the line splits, the face's grading staying with the part
    // that holds its label (see [`split_keepers`]).
    // The new line splits faces by their entries as read.
    if let Some(old) = &before {
        let ids = read_node_ids(&members[..members.len() - 1], old);
        let read: Vec<(usize, Vec<(usize, usize)>)> = (1..=old.faces.len())
            .filter_map(|f| {
                let (_, read) = next.face_entries.iter().find(|(r, _)| *r == old.face_ids[f - 1])?;
                let entries = read.iter().map(|&(id, k)| Some((ids.iter().position(|n| *n == id)?, usize::try_from(k).ok()?))).collect::<Option<Vec<_>>>()?;
                (!entries.is_empty()).then_some((f - 1, entries))
            })
            .collect();
        next.face_read = read;
    }
    let after = arrange(&members, &next)?;
    let Some(new) = &after else {
        write_container(doc, container, site, &members, &parcels, line_style, next)?;
        return write_feature_line(doc, common, name, new_id, container, chosen);
    };
    // The first line of a site without members has the outside face alone
    // before it: a closed one closes a region (measured: a closed line in
    // the template's `Site` takes a grading of its inside).
    if before.as_ref().map_or(1, |old| old.faces.len()) == new.faces.len() {
        write_container(doc, container, site, &members, &parcels, line_style, next)?;
        let line = write_feature_line(doc, common, name, new_id, container, chosen)?;
        let Some(old) = &before else { return Ok(line) };
        // A parcel whose face the line entered takes the face's new id and
        // label (PD03: face 3, (25, 25)).
        for (i, h) in parcels.iter().enumerate().filter(|(i, h)| **h != 0 && old.face_ids.get(i + 1) != new.face_ids.get(i + 1)) {
            let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(*h)) else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            let refs = a.typed_handles();
            let (Some((number, _)), style, label_style) = (a.parcel_face(), refs.get(3).map_or(0, |r| r.0), refs.get(4).map_or(0, |r| r.0)) else { continue };
            let common = x.common.clone();
            write_parcel(doc, common, site, number, new.face_ids[i + 1], &new.faces[i + 1].outline(), new.faces[i + 1].label, style, label_style)?;
        }
        return Ok(line);
    }
    let was: Vec<Option<i32>> = (1..new.faces.len()).map(|i| before.as_ref()?.face_at(new.faces[i].label, 0)).collect();
    let owners: Vec<u64> = was.iter().map(|f| f.and_then(|f| parcels.get(f as usize - 2).copied()).unwrap_or(0)).collect();
    let mut distinct = parcels.clone();
    distinct.sort_unstable();
    distinct.dedup();
    let earlier: Vec<(u64, i32, Vector2, u64, u64, EntityCommon)> = distinct
        .iter()
        .filter(|h| **h != 0)
        .map(|h| match doc.get_entity(Handle::new(*h)) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => {
                    let refs = a.typed_handles();
                    a.parcel_face().zip(a.parcel_label()).map(|((n, _), l)| (*h, n, l, refs.get(3).map_or(0, |r| r.0), refs.get(4).map_or(0, |r| r.0), x.common.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or_else(|| invalid("a parcel of the site cannot be read"))?;
    let split = |f: i32| was.iter().filter(|x| **x == Some(f)).count() > 1;
    let graded: Vec<usize> = (0..was.len()).filter(|i| owners[*i] == 0 && was[*i].is_none_or(split)).collect();
    // The part that keeps a split face's id, and the one its grading
    // stays with (measured: split across, along and through corners).
    let old = before.as_ref().ok_or_else(|| invalid("a split face has no arrangement"))?;
    let (keeps, moves) = split_keepers(old, new, &was, &graded);
    // The faces' entries as read: a drawing opened or written in the
    // session keeps them where the arrangement replays others (measured:
    // (1010, 210) to (1000, 210) read, the line from objects past it).
    let read_entries: Vec<Option<(i32, i32)>> = (1..=old.faces.len())
        .map(|f| {
            let &(n, k) = next.face_read.iter().find(|x| x.0 == f - 1)?.1.first()?;
            old.outgoing.get(n).is_some_and(|o| k < o.len()).then_some((n as i32 + 1, k as i32))
        })
        .collect();
    let order: Vec<usize> = next
        .actor
        .and_then(|k| {
            let fresh: Vec<usize> = new.edges.get(k)?.vertices.iter().filter(|v| v.inserted && !old.nodes.iter().any(|q| (q.0 - new.nodes[v.node as usize - 1].0).length() < 1e-9)).map(|v| v.node as usize - 1).collect();
            Some(piece_order(new, old, k, &fresh))
        })
        .unwrap_or_default();
    let mut holders = if next.marks == Marks::FromObjects { entry_end_holders(old, new, &was, &graded, &read_entries, &order) } else { split_holders(old, new, &was, &graded) };
    // Each time a drawn line is put on the site again the parts of a face
    // it splits trade the face's object: after an odd count of puts since
    // the line first split the face, the other part holds it (measured: a
    // rectangle split by a line's first of two segments, 7 puts, and by its
    // second, 3, against 4 for a line of one segment and 6 for a split by
    // the second of three).
    if next.drawn.is_some() {
        let n = members[members.len() - 1].path.len();
        for h in holders.iter_mut() {
            let Some(f) = was[*h] else { continue };
            let parts: Vec<usize> = graded.iter().copied().filter(|i| was[*i] == Some(f)).collect();
            let [p, q] = parts[..] else { continue };
            let mut puts = members[members.len() - 1].closed() as usize;
            let parts_at = |members: &[Member], j: usize| -> Result<usize, DxfError> {
                let a = drawn_state(members, next.outside, j, false)?;
                Ok((2..=a.faces.len()).filter(|g| old.face_at(a.faces[g - 1].label, 0) == Some(f)).count())
            };
            // ... and so does the put of the line it was drawn from where
            // that line closes the split from its loose end (measured: a
            // line from a line's end on across another; from a line's inner
            // point, no trade).
            // ponytail: two samples tell the end from the inner point; a
            // line drawn to a line's point puts it twice (no trade).
            let start = members[members.len() - 1].path[0].0;
            let met = next.drawn.as_ref().and_then(|d| d.met).filter(|(o, at_end)| {
                let ends = [members[*o].path.first(), members[*o].path.last()];
                !at_end && !members[*o].closed() && ends.iter().flatten().any(|e| (e.0 - start).length() <= 1e-9 * (1.0 + start.x.abs().max(start.y.abs())))
            });
            let others: Vec<Member> = met.map(|(o, _)| members.iter().enumerate().filter(|(i, _)| *i != o).map(|(_, m)| m.clone()).collect()).unwrap_or_default();
            for j in (2..=n).rev() {
                if parts_at(&members, j)? < 2 {
                    break;
                }
                puts += drawn_times(&members[members.len() - 1], j);
                if met.is_some() && j == 2 && parts_at(&others, j)? < 2 {
                    puts += 1;
                }
            }
            if puts % 2 == 1 {
                *h = if *h == p { q } else { p };
            }
        }
    }
    let renumbered;
    let first = new;
    let new = if keeps.is_empty() {
        new
    } else {
        next.face_keep = keeps;
        renumbered = arrange(&members, &next)?;
        renumbered.as_ref().ok_or_else(|| invalid("a split face has no arrangement"))?
    };
    // The parts keep their places; a kept id moves the faces' records.
    let place = |i: usize| new.faces.iter().skip(1).position(|f| (f.label - first.faces[i + 1].label).length() < 1e-9).unwrap_or(i);
    let holders: Vec<usize> = holders.iter().map(|i| place(*i)).collect();
    for (from, label, f) in moves {
        let Some(kept) = new.face_number(from) else { continue };
        let Some(part) = new.face_at(label, kept) else { continue };
        if part != kept && old.face_at(new.faces[part as usize - 1].label, 0) == Some(f) {
            let to = new.face_id(part);
            if let Some(g) = next.gradings.iter_mut().find(|g| g.0 == from) {
                g.0 = to;
            }
        }
    }
    next.split_faces = graded.iter().filter(|i| was[**i].is_some()).map(|i| new.face_ids[i + 1]).collect();
    next.split_kept = holders.iter().map(|i| new.face_ids[i + 1]).collect();
    // A graded face the line only reaches into (a loose end inside it, a
    // node on its side) keeps its grading's place at its new elevation
    // (measured: face 7 at (1015, 70), 2.3077 to 1.875).
    for (id, g) in &next.gradings {
        let (Some(a), Some(b)) = (old.face_number(*id), new.face_number(*id)) else { continue };
        if graded.iter().any(|i| new.face_ids[i + 1] == *id) {
            continue;
        }
        let z = face_z(new, b);
        if (z - face_z(old, a)).abs() > 1e-9 {
            let label = old.faces[a as usize - 1].label;
            let [x, y, _] = super::grading_entity::grading_anchor(doc, Handle::new(*g)).unwrap_or([label.x, label.y, 0.0]);
            super::grading_entity::move_face_grading(doc, Handle::new(*g), [x, y, z])?;
        }
    }
    for i in graded {
        let f = &new.faces[i + 1];
        let anchor = [f.label.x, f.label.y, face_z(new, i as i32 + 2)];
        match next.gradings.iter().find(|g| g.0 == new.face_ids[i + 1]) {
            Some(g) => super::grading_entity::move_face_grading(doc, Handle::new(g.1), anchor)?,
            None => {
                let grading = super::grading_entity::add_face_grading(doc, anchor)?;
                next.gradings.push((new.face_ids[i + 1], grading.value()));
            }
        }
    }
    write_container(doc, container, site, &members, &owners, line_style, next)?;
    let line = write_feature_line(doc, common, name, new_id, container, chosen)?;
    for (h, number, label, style, label_style, common) in earlier {
        let faces: Vec<i32> = owners.iter().enumerate().filter(|(_, o)| **o == h).map(|(i, _)| i as i32 + 2).collect();
        // The label's elevation: the mean of the nodes on the parcel's
        // outline, the segments with its faces on one side only (PD01:
        // 11 / 6; PD08: 22 / 8).
        let mut outline: Vec<i32> = Vec::new();
        for e in &new.edges {
            for (k, v) in e.vertices.iter().enumerate() {
                let Some(next) = e.vertices.get(k + 1) else { continue };
                if faces.contains(&v.faces.0) != faces.contains(&v.faces.1) {
                    outline.extend([v.node, next.node]);
                }
            }
        }
        outline.sort_unstable();
        outline.dedup();
        let z = outline.iter().map(|n| new.nodes[*n as usize - 1].1).sum::<f64>() / outline.len().max(1) as f64;
        // Its faces by id (PD01: 4, 5; PD08: 8 to 11).
        let mut ids: Vec<i32> = faces.iter().map(|f| new.face_id(*f)).collect();
        ids.sort_unstable();
        write_parcel_over(doc, common, site, number, &ids, &[], label, z, style, label_style)?;
    }
    Ok(line)
}

/// What [`split_keepers`] finds: the faces (index, point) whose id goes
/// with the part at their westmost corner, and the faces whose grading
/// goes to the part holding their old label (id, label, face).
type SplitKeepers = (Vec<(usize, Vector2)>, Vec<(i32, Vector2, i32)>);

/// For each face of `old` no parcel covers that the new line splits
/// (`was`: the face of `old` each part of `new` lies in; `graded`: the
/// parts no parcel covers): the faces (index, point) whose id goes with
/// the part at the face's westmost corner (least x, then y; a node where
/// lines meet or end, not a bend of one line: measured on a loop of one
/// line split across both ways, and on a face with loose ends inside split
/// by lines from objects either way) where the arrangement leaves it with
/// another (see [`build_keeping`]), and the faces whose grading goes to
/// the part holding the face's old label, the one keeping the id where
/// the label is on the line (measured: a rectangle split across, along
/// and through its corners): (id, label, face).
// ponytail: a westmost corner on the new line itself leaves the id where
// the arrangement put it.
fn split_keepers(old: &Arrangement, new: &Arrangement, was: &[Option<i32>], graded: &[usize]) -> SplitKeepers {
    let (mut keeps, mut moves) = (Vec::new(), Vec::new());
    let mut faces: Vec<i32> = graded.iter().filter_map(|i| was[*i]).collect();
    faces.sort_unstable();
    faces.dedup();
    let at = |a: &Arrangement, n: i32| a.nodes[n as usize - 1].0;
    for f in faces {
        let parts: Vec<usize> = graded.iter().copied().filter(|i| was[*i] == Some(f)).collect();
        if parts.len() < 2 {
            continue;
        }
        let id = old.face_id(f);
        let Some(corner) = face_nodes(old, f).into_iter().filter(|n| old.degree.get(*n as usize - 1).is_some_and(|x| *x != 2)).map(|n| at(old, n)).min_by(|p, q| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y))) else { continue };
        let holds = |i: usize| face_nodes(new, i as i32 + 2).into_iter().any(|n| (at(new, n) - corner).length() < 1e-9);
        let corner_parts: Vec<usize> = parts.iter().copied().filter(|i| holds(*i)).collect();
        let Some(holder) = parts.iter().copied().find(|i| new.face_ids[i + 1] == id) else { continue };
        let keeper = match corner_parts[..] {
            [k] => k,
            _ => holder,
        };
        if keeper != holder {
            keeps.push((f as usize - 1, corner));
        }
        moves.push((id, old.faces[f as usize - 1].label, f));
    }
    (keeps, moves)
}

/// For each face of `old` no parcel covers that the new line splits (as
/// in [`split_keepers`]): the part holding the first half-edge round the
/// face from its entry (along the side its entry's node starts, the face
/// on its left) that the line left whole (measured: split across with the
/// entry's side cut, and through the corner after it).
// ponytail: half-edges are matched by their ends; an arc and a chord
// between the same two nodes are not told apart.
fn split_holders(old: &Arrangement, new: &Arrangement, was: &[Option<i32>], graded: &[usize]) -> Vec<usize> {
    let at = |a: &Arrangement, n: i32| a.nodes[n as usize - 1].0;
    let mut faces: Vec<i32> = graded.iter().filter_map(|i| was[*i]).collect();
    faces.sort_unstable();
    faces.dedup();
    faces
        .into_iter()
        .filter(|f| graded.iter().filter(|i| was[**i] == Some(*f)).count() > 1)
        .filter_map(|f| {
            // The face's half-edges run from its entry the other way round
            // from the arrangement's: the last one first; but where the
            // line leaves the entry's half-edge and the one before it
            // whole, the other part holds it where it holds a whole one
            // (measured: a rectangle split across, at a corner and through
            // the entry's half-edge, and lines from the outside across a
            // face to a group of lines joined to its side; a square's corner
            // away from its entry cut off, each way).
            let part_of = |(p, q): (i32, i32)| {
                let (p, q) = (at(old, p), at(old, q));
                new.halves.iter().find(|((x, y), _)| (at(new, *x) - p).length() < 1e-9 && (at(new, *y) - q).length() < 1e-9).map(|h| h.1 as usize - 2)
            };
            let round: Vec<(i32, i32)> = old.halves.iter().filter(|h| h.1 == f).map(|h| h.0).collect();
            let parts: Vec<usize> = graded.iter().copied().filter(|i| was[*i] == Some(f)).collect();
            let entry = old.faces.get(f as usize - 1).and_then(|x| x.entries.first()).and_then(|&(node, k)| Some((node, *old.outgoing.get(node as usize - 1)?.get(k as usize)?)));
            let before = entry.and_then(|e| {
                let l = face_cycles(old, f).into_iter().find(|l| l.contains(&e))?;
                Some(l[(l.iter().position(|h| *h == e)? + l.len() - 1) % l.len()])
            });
            if let (Some(a), Some(b), [p, q]) = (entry.and_then(part_of), before.and_then(part_of), &parts[..]) {
                let other = if a == *p { *q } else { *p };
                if a == b && (a == *p || a == *q) && round.iter().any(|h| part_of(*h) == Some(other)) {
                    return Some(other);
                }
            }
            round.into_iter().rev().find_map(part_of)
        })
        .filter(|i| graded.contains(i))
        .collect()
}

/// For each face of `old` a line from objects splits (as in
/// [`split_holders`]): the part holding the node its entry's half-edge
/// ends at, or the next one round the face the line does not pass
/// (measured: lines from objects across faces from either side, opened
/// again and in a session, 0x420 where the part on the right holds it);
/// where the line's crossing of the entry's half-edge comes first of its
/// crossings round the face (`order`: the new nodes as numbered), the
/// node the half-edge after it ends at (measured: lines from objects
/// across a triangle's corner at its entry's end, both ways and from
/// either side, against across its other corners).
fn entry_end_holders(old: &Arrangement, new: &Arrangement, was: &[Option<i32>], graded: &[usize], read: &[Option<(i32, i32)>], order: &[usize]) -> Vec<usize> {
    let mut faces: Vec<i32> = graded.iter().filter_map(|i| was[*i]).collect();
    faces.sort_unstable();
    faces.dedup();
    faces
        .into_iter()
        .filter_map(|f| {
            let parts: Vec<usize> = graded.iter().copied().filter(|i| was[*i] == Some(f)).collect();
            if parts.len() < 2 {
                return None;
            }
            let (node, k) = read.get(f as usize - 1).copied().flatten().or_else(|| old.faces.get(f as usize - 1)?.entries.first().copied())?;
            let to = *old.outgoing.get(node as usize - 1)?.get(k as usize)?;
            let round = face_cycles(old, f).into_iter().find(|l| l.contains(&(node, to)))?;
            let start = round.iter().position(|h| *h == (node, to))?;
            // The line's crossings on the half-edges round the face, by
            // their place in `order`.
            let rank = |h: (i32, i32)| {
                let (p, q) = (old.nodes[h.0 as usize - 1].0, old.nodes[h.1 as usize - 1].0);
                order.iter().position(|i| {
                    let c = new.nodes[*i].0;
                    let d = q - p;
                    let len2 = d.x * d.x + d.y * d.y;
                    let t = ((c.x - p.x) * d.x + (c.y - p.y) * d.y) / len2.max(f64::MIN_POSITIVE);
                    t > 1e-9 && t < 1.0 - 1e-9 && ((c.x - p.x) * d.y - (c.y - p.y) * d.x).abs() <= 1e-6 * len2.sqrt()
                })
            };
            let first = rank((node, to)).is_some_and(|r| round.iter().filter(|h| **h != (node, to)).filter_map(|h| rank(*h)).all(|o| r < o));
            (first as usize..round.len()).find_map(|s| {
                let p = old.nodes[round[(start + s) % round.len()].1 as usize - 1].0;
                let holding: Vec<usize> = parts.iter().copied().filter(|i| new.face_at(p, *i as i32 + 2) == Some(*i as i32 + 2)).collect();
                (holding.len() == 1).then(|| holding[0])
            })
        })
        .collect()
}

/// The elevation a face's grading takes: over the half-edges round face
/// `face` (number; a segment with the face on both sides counts twice),
/// the mean elevation of the node each one's segment starts at in its
/// edge's own direction (measured: a rectangle split across, along and
/// through its corners, 0, 2, 2.5; a face with loose ends inside, 30 / 13
/// and 30 / 16; one of 20 half-edges, 4.75).
fn face_z(a: &Arrangement, face: i32) -> f64 {
    let (mut sum, mut count) = (0.0, 0);
    for e in &a.edges {
        for (k, v) in e.vertices.iter().enumerate() {
            if e.vertices.get(k + 1).or(e.vertices.first().filter(|_| k + 1 == e.vertices.len() && v.faces != (0, 0))).is_some() {
                let n = (v.faces.0 == face) as i32 + (v.faces.1 == face) as i32;
                sum += n as f64 * a.nodes[v.node as usize - 1].1;
                count += n;
            }
        }
    }
    sum / count.max(1) as f64
}

/// The nodes on the outline of face `face` (number).
fn face_nodes(a: &Arrangement, face: i32) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    for e in &a.edges {
        for (k, v) in e.vertices.iter().enumerate() {
            if let Some(next) = e.vertices.get(k + 1).or(e.vertices.first().filter(|_| k + 1 == e.vertices.len() && v.faces != (0, 0))) {
                if (v.faces.0 == face) != (v.faces.1 == face) {
                    out.extend([v.node, next.node]);
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Replaces the vertices of `feature_line` (a feature line on a site this
/// crate writes) with `vertices` (the rules of
/// [`add_feature_line_vertices`]): the site's container is written again
/// with the line's new points. A point at the place of one the line had
/// keeps its node id, and an elevation point that stays one its key; the
/// other points take the container's next free ids and keys, as the
/// application gives the points it inserts. The line must not cross or
/// touch the site's other members.
pub fn set_feature_line_vertices(doc: &mut CadDocument, feature_line: Handle, vertices: &[FeatureLineVertex]) -> Result<(), DxfError> {
    let n = vertices.len();
    if n < 2 || vertices.iter().any(|v| !v.point.x.is_finite() || !v.point.y.is_finite() || !v.point.z.is_finite() || !v.bulge.is_finite()) || vertices.windows(2).any(|w| w[0].point.x == w[1].point.x && w[0].point.y == w[1].point.y) {
        return Err(invalid("a feature line needs two or more finite points, apart in plan"));
    }
    if vertices[0].elevation_point || vertices[n - 1].elevation_point {
        return Err(invalid("the ends of a feature line are PIs"));
    }
    let Some(EntityType::Extended(x)) = doc.get_entity(feature_line) else { return Err(invalid("feature line not found")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("the record is not a feature line")) };
    if a.dxf_name != "AECC_FEATURE_LINE" {
        return Err(invalid("the record is not a feature line"));
    }
    let container = a.typed_handles().get(1).map(|r| Handle::new(r.0)).ok_or_else(|| invalid("the feature line has no container"))?;
    let edge = a.feature_line_edge();
    let site = object(doc, container).map(|o| o.owner).ok_or_else(|| invalid("the feature line's container is missing"))?;
    let (container, mut members, parcels, line_style, next) = members_of(doc, site)?;
    let i = members.iter().position(|m| m.handle == feature_line.value()).ok_or_else(|| invalid("the site does not list the feature line"))?;
    // A closed line stays closed; its first point repeated last (as
    // `feature_line_vertices` reads it) is the closing, not a vertex.
    let closed = members[i].closed;
    let vertices = match vertices {
        [first, .., last] if closed && first.point.x == last.point.x && first.point.y == last.point.y => &vertices[..n - 1],
        _ => vertices,
    };
    let n = vertices.len();
    let path: Vec<PathPoint> = vertices.iter().enumerate().map(|(i, v)| (Vector2::new(v.point.x, v.point.y), Some(v.bulge).filter(|b| *b != 0.0 && (i + 1 < n || closed)))).collect();
    let before = arrangement_of(&members, next.outside).ok().map(|mut a| {
        next.number_faces(&mut a);
        a
    });
    let old = &members[i];
    // A closed line's inside face grading lies over the line as it was.
    let old_points: Vec<(Vector3, f64)> = old.path.iter().zip(&old.elevations).map(|(p, z)| (Vector3::new(p.0.x, p.0.y, *z), p.1.unwrap_or(0.0))).collect();
    let inside = match closed {
        true => {
            let (lo, hi) = super::box_graphic::feature_line_box(&old_points, true, false);
            super::box_graphic::face_gradings_over(doc, site, lo, hi)
        }
        false => Vec::new(),
    };
    // A line keeping its number of points keeps their ids in order (a
    // moved line: measured), else a point at the place of one keeps its.
    let same_count = old.path.len() == vertices.len();
    let ids = vertices
        .iter()
        .enumerate()
        .map(|(i, v)| match if same_count { Some(i) } else { old.path.iter().position(|p| p.0.x == v.point.x && p.0.y == v.point.y) } {
            Some(k) => (old.ids.get(k).map_or(0, |x| x.0), if v.elevation_point && old.elevation_points[k] { old.ids.get(k).map_or(0, |x| x.1) } else { 0 }),
            None => (0, 0),
        })
        .collect();
    // Only the elevations changed: the application puts the line on the
    // site again (see [`Marks::Reelevated`]); else it is an edit in plan.
    let reelevated = old.path.len() == path.len() && old.path.iter().zip(&path).all(|(a, b)| a.0 == b.0 && a.1 == b.1) && old.elevation_points.iter().zip(vertices).all(|(a, v)| *a == v.elevation_point);
    // A graded site takes an edit of the elevations of a lone line alone:
    // no grading keeps it and no other member meets it, so its gradings
    // stay as they are (measured: a lone line of a graded site raised, its
    // nodes take the new elevations; the members keep their order and the
    // gradings' lists, faces, nodes and edges are as read).
    if next.elements.is_some() && !(reelevated && lone(&members, &next, i)) {
        ungraded(&next)?;
    }
    // The point after a PI the edit deleted loses its follow marks.
    let plain: Vec<usize> = (0..old.path.len().saturating_sub(1))
        .filter(|k| !path.iter().any(|p| p.0 == old.path[*k].0))
        .filter_map(|k| path.iter().position(|p| p.0 == old.path[k + 1].0))
        .collect();
    let crossings: Vec<Vector2> = old.read.as_ref().map(|r| r.inserted.iter().map(|x| x.0).collect()).unwrap_or_default();
    let read = old.read.as_ref().map(|r| ReadEdge { flags: r.flags, plain: if reelevated { Vec::new() } else { plain }, points: Vec::new(), inserted: if reelevated { Vec::new() } else { r.inserted.clone() }, inserted_z: if reelevated { Vec::new() } else { r.inserted_z.clone() }, shape: Vec::new() });
    members[i] = Member {
        read,
        handle: old.handle,
        path,
        elevations: vertices.iter().map(|v| v.point.z).collect(),
        elevation_points: vertices.iter().map(|v| v.elevation_point).collect(),
        kind: MemberKind::FeatureLine,
        ids,
        closed,
    };
    let mut next = NextIds { edited: true, marks: if reelevated { Marks::Reelevated } else { Marks::Moved }, actor: Some(i), ..next };
    let arranged = |members: &[Member], next: &NextIds| -> Result<Arrangement, DxfError> {
        let mut a = arrangement_of(members, next.outside)?;
        next.number_faces(&mut a);
        Ok(a)
    };
    if reelevated {
        // Its crossings become new nodes, and it the newest member.
        for m in members.iter_mut() {
            if let Some(r) = m.read.as_mut() {
                let keep: Vec<bool> = r.inserted.iter().map(|x| !crossings.iter().any(|q| q.distance(&x.0) <= 1e-9)).collect();
                let mut k = keep.iter();
                r.inserted.retain(|_| *k.next().unwrap_or(&true));
                let mut k = keep.iter();
                r.inserted_z.retain(|_| *k.next().unwrap_or(&true));
            }
        }
        // A graded site keeps its members' order (its gradings' lists
        // follow it); else the line becomes the newest member.
        if next.elements.is_none() {
            let line = members.remove(i);
            members.push(line);
            if i < next.edge_ids.len() {
                let id = next.edge_ids.remove(i);
                next.edge_ids.push(id);
            }
            next.actor = Some(members.len() - 1);
        }
    }
    let mut after = arranged(&members, &next)?;
    // A parcel's face the edit leaves whole keeps its id, and the regions
    // the edit closes take the next free ones (measured: a line moved out
    // over a parcel's segment, face 2 kept; a PI put out of it, the new
    // region 3).
    if let Some(before) = &before {
        let whole = |f: usize, after: &Arrangement| {
            before.face_at(after.faces[f].label, 0).filter(|b| {
                *b > 1 && parcels.get(*b as usize - 2).is_some_and(|h| *h != 0) && (1..after.faces.len()).filter(|g| before.face_at(after.faces[*g].label, 0) == Some(*b)).count() == 1
            })
        };
        let kept: Vec<(usize, i32)> = (1..after.faces.len()).filter(|f| before.face_number(after.face_ids[*f]).is_none()).filter_map(|f| whole(f, &after).map(|b| (f, before.face_id(b)))).filter(|(_, id)| !after.face_ids.contains(id)).collect();
        if !kept.is_empty() {
            let raw = arrangement_of(&members, next.outside)?;
            let mut free = before.next_face;
            for f in 1..after.faces.len() {
                if before.face_number(after.face_ids[f]).is_some() {
                    continue;
                }
                let id = match kept.iter().find(|k| k.0 == f) {
                    Some(k) => k.1,
                    None => {
                        free += 1;
                        free - 1
                    }
                };
                next.face_map.insert(0, (raw.face_ids[f], id));
            }
            after = arranged(&members, &next)?;
        }
    }
    // A region the edit closes takes a grading, as one a new line closes
    // does (measured: a PI inserted so that a line crosses another twice);
    // the gradings of the regions that stay follow them. A graded site
    // takes only a lone line's new elevations: its faces and their
    // gradings stay as read.
    if let Some(before) = before.as_ref().filter(|_| next.elements.is_none()) {
        let mut gradings = Vec::new();
        for (id, g) in &next.gradings {
            let Some(f) = before.face_number(*id) else { continue };
            if let Some(now) = after.face_at(before.faces[f as usize - 1].label, 0) {
                gradings.push((after.face_id(now), *g));
            }
        }
        // A line edited across parcel segments may leave the parcels'
        // faces as they were (measured: a line moved out over one, a PI
        // put out of one so the line closes a region outside it); one
        // that splits a parcel's face is not written here.
        if (1..after.faces.len()).any(|f| before.face_number(after.face_ids[f]).is_none() && before.face_at(after.faces[f].label, 0).is_some_and(|b| parcels.get(b as usize - 2).is_some_and(|h| *h != 0))) {
            return Err(invalid("the feature line splits a parcel of the site"));
        }
        // The faces a lot line bounds take no grading (measured: the
        // region a PI put out of a parcel closes).
        let on_lot_line = |f: usize| after.edges.iter().zip(&members).any(|(e, m)| matches!(m.kind, MemberKind::LotLine { .. }) && e.vertices.iter().any(|v| v.faces.0 == f as i32 + 1 || v.faces.1 == f as i32 + 1));
        for f in 1..after.faces.len() {
            let id = after.face_ids[f];
            if parcels.get(f - 1).is_some_and(|h| *h != 0) || gradings.iter().any(|g| g.0 == id) || before.face_at(after.faces[f].label, 0).is_some_and(|b| b > 1) || on_lot_line(f) {
                continue;
            }
            let grading = super::grading_entity::add_face_grading(doc, [after.faces[f].label.x, after.faces[f].label.y, face_z(&after, f as i32 + 1)])?;
            gradings.push((id, grading.value()));
        }
        next.gradings = gradings;
    }
    write_container(doc, container, site, &members, &parcels, line_style, next)?;
    // Its drawn box, and that of each grading on it (its daylight's
    // points with its own), are drawn again (measured: a footprint's new
    // elevations redraw the line's box and its face grading's).
    let points: Vec<(Vector3, f64)> = vertices.iter().map(|v| (v.point, v.bulge)).collect();
    let (lo, hi) = super::box_graphic::feature_line_box(&points, closed, true);
    super::box_graphic::draw_box(doc, feature_line, lo, hi);
    let (lo, hi) = super::box_graphic::feature_line_box(&points, closed, false);
    for g in site_gradings(doc, container).into_iter().filter(|g| g.grading != Handle::NULL && Some(g.footprint_edge) == edge) {
        let daylight = super::grading_add::grade_to_distance_of(doc, g.grading).map(|x| x.daylight).unwrap_or_default();
        if let Some((lo, hi)) = super::box_graphic::extents(daylight.iter().map(|p| Vector3::new(p[0], p[1], p[2])).chain([lo, hi])) {
            super::box_graphic::draw_box(doc, g.grading, lo, hi);
        }
    }
    // Its inside face's grading takes the line's box (measured: a closed
    // footprint's PI raised 2, its face grading's box 100..102).
    for h in inside {
        super::box_graphic::draw_box(doc, h, lo, hi);
    }
    Ok(())
}

/// Label style tree paths (under the label node) of the default parcel
/// area label style: drawings of the older template and of the newer one
/// (WC64base).
const PARCEL_AREA_LABELS: [[i32; 3]; 2] = [[2, 0x0F00_C032, DEFAULT_STYLE_ID], [2, 0x0F00_B432, DEFAULT_STYLE_ID]];

/// The parcel segment record (`AECC_PARCEL_SEGMENT`, a lot line; its
/// points are its edge in the site's container):
///
/// ```text
/// BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04, 6 bits 010010,
/// 128 zero bits, BL 0, BL edge id, 10 bits 1101010100, BS 0x04BE
/// references: soft pointer 0, the container twice (hard), soft pointer 0,
///   hard pointer 0
/// texts: "AeccImpLotLine", "", ""
/// ```
// ponytail: the 128 zero bits and the 7-bit run are the same in every
// sample (WP03 to WP14); name them once a segment varies them.
fn write_lot_line(
    doc: &mut CadDocument,
    mut common: EntityCommon,
    edge: i32,
    container: Handle,
    graphic: Option<Vec<u8>>,
) -> Result<Handle, DxfError> {
    common.graphic_data = graphic;
    let refs = vec![soft_pointer(0), hard_pointer(container.value()), hard_pointer(container.value()), soft_pointer(0), hard_pointer(0)];
    let strings = vec!["AeccImpLotLine".to_string(), String::new(), String::new()];
    put_entity(
        doc,
        "AECC_PARCEL_SEGMENT",
        common,
        |w| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                w.write_bit_long(v);
            }
            bits(w, "010010");
            bits(w, &"0".repeat(128));
            w.write_bit_long(0);
            w.write_bit_long(edge);
            bits(w, "1101010100");
            w.write_bit_short(VERSION);
        },
        Body { refs, strings },
    )
}

/// The parcel record (`AECC_PARCEL` named `AeccImpFace` with a site):
///
/// ```text
/// BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04, B 0, BL 0, 3 bits 101
/// RC 3 keys: 0x0D00800A BL 0, 0x02008022 BD 0.1, 0x0200800B BD 1/24
/// BL 0 (one-byte form), 121 zero bits
/// BL number, BL 0, BL 0, BD 0, 3BD label location, BL 80, BL 1,
/// 3BD label location, BL 2, BL n, n x BL face, BL 0, B 0, BS 0x04BE
/// references: soft pointer 0, the site (hard), hard ownership 0, the
///   parcel style (hard), the area label style (hard)
/// texts: "AeccImpFace", "", "" (the application names the parcel from
///   its style and number)
/// ```
///
/// The label location is a point inside the parcel (see `label_point`);
/// a parcel's area and
/// boundary come from its face in the site's container (WP03 to WP14:
/// parcels of other areas have the same record).
/// The proxy-graphics class word and kind the application writes on
/// parcel records (Labels-Parcels.dwg; `AeccDbFace (AeccLand130)`).
const PARCEL_GRAPHIC_KIND: u32 = 3;
const PARCEL_GRAPHIC_WORD: &str = "AeccDbFace (AeccLand130)";

#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn write_parcel(doc: &mut CadDocument, common: EntityCommon, site: Handle, number: i32, face: i32, outline: &[Vec<Vector3>], label: Vector2, style: u64, label_style: u64) -> Result<Handle, DxfError> {
    write_parcel_over(doc, common, site, number, &[face], outline, label, 0.0, style, label_style)
}

/// [`write_parcel`] over the faces `faces` (`BL 2, BL n, n x BL face`; a
/// feature line splitting a parcel's face leaves the parcel over the
/// parts, PD01) with the label at elevation `z`.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn write_parcel_over(doc: &mut CadDocument, common: EntityCommon, site: Handle, number: i32, faces: &[i32], outline: &[Vec<Vector3>], label: Vector2, z: f64, style: u64, label_style: u64) -> Result<Handle, DxfError> {
    write_parcel_parts(doc, common, site, number, label, &[(label, faces.to_vec())], outline, z, style, label_style)
}

/// [`write_parcel_over`] for a parcel of several parts (`BL 80, BL k,
/// k x {3BD label location, BL 2, BL n, n x BL face}`): a parcel union
/// lists the parts it joined after its own, each with the label location
/// the joined parcel had (U1).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn write_parcel_parts(doc: &mut CadDocument, mut common: EntityCommon, site: Handle, number: i32, label: Vector2, parts: &[(Vector2, Vec<i32>)], outline: &[Vec<Vector3>], z: f64, style: u64, label_style: u64) -> Result<Handle, DxfError> {
    let byte = |w: &mut crate::io::dwg::dwg_stream_writers::DwgMergedWriter, v: u8| bits(w, &format!("{v:08b}"));
    // The outline the record's proxy graphics sketch (one closed piece
    // per boundary loop); a parcel over several faces has no single face
    // loop, and goes without one.
    common.graphic_data = (!outline.is_empty())
        .then(|| graphic_image(PARCEL_GRAPHIC_KIND, PARCEL_GRAPHIC_WORD, 2, Vector3::new(label.x, label.y, z), outline));
    let refs = vec![soft_pointer(0), hard_pointer(site.value()), Ref(DwgReferenceType::HardOwnership, 0), hard_pointer(style), hard_pointer(label_style)];
    let strings = vec!["AeccImpFace".to_string(), String::new(), String::new()];
    put_entity(
        doc,
        "AECC_PARCEL",
        common,
        |w| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                w.write_bit_long(v);
            }
            w.write_bit(false);
            w.write_bit_long(0);
            bits(w, "101");
            byte(w, 3);
            w.write_bit_long(0x0D00_800A);
            w.write_bit_long(0);
            w.write_bit_long(0x0200_8022);
            w.write_bit_double(0.1);
            w.write_bit_long(0x0200_800B);
            w.write_bit_double(1.0 / 24.0);
            bl_byte(w, 0);
            bits(w, &"0".repeat(121));
            for v in [number, 0, 0] {
                w.write_bit_long(v);
            }
            w.write_bit_double(0.0);
            for v in [label.x, label.y, z] {
                w.write_bit_double(v);
            }
            w.write_bit_long(80);
            w.write_bit_long(parts.len() as i32);
            for (at, faces) in parts {
                for v in [at.x, at.y, z] {
                    w.write_bit_double(v);
                }
                w.write_bit_long(2);
                w.write_bit_long(faces.len() as i32);
                for face in faces {
                    w.write_bit_long(*face);
                }
            }
            w.write_bit_long(0);
            w.write_bit(false);
            w.write_bit_short(VERSION);
        },
        Body { refs, strings },
    )
}

/// Adds a lot line (a parcel segment) through `vertices` on `site`, closed
/// back to the first vertex when `closed`, and writes the parcels of the
/// faces it makes. With `meet`, the line may cross or touch the site's
/// other lot lines: each is split where they meet, the faces they cut are
/// split and the parcels of the parts are written (every parcel's label
/// moves into what is left of its face). Returns the segment and the new
/// parcels.
#[expect(clippy::too_many_arguments, reason = "each argument is a separate part of the site state it reads or updates")]
fn add_lot_line_on(doc: &mut CadDocument, site: Handle, points: &[(Vector2, f64)], closed: bool, meet: bool, layer: Option<&str>, member_record: Option<u64>, opts: &LotLineOptions, record: impl FnOnce(&mut CadDocument, EntityCommon, i32, Handle) -> Result<Handle, DxfError>) -> Result<(Handle, Vec<Handle>), DxfError> {
    let n = points.len();
    let vertices: Vec<Vector2> = points.iter().map(|p| p.0).collect();
    let path: Vec<PathPoint> = points.iter().enumerate().map(|(i, p)| (p.0, Some(p.1).filter(|b| *b != 0.0 && (closed || i + 1 < n)))).collect();
    if points.iter().any(|p| !p.1.is_finite()) {
        return Err(invalid("a bulge is not finite"));
    }
    let area2: f64 = (0..n).map(|i| vertices[i].cross(&vertices[(i + 1) % n])).sum();
    if vertices.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) || (closed && (n < 3 || area2.abs() < 1e-9)) || n < 2 {
        return Err(invalid(if closed { "a closed lot line needs three or more finite vertices enclosing an area" } else { "a lot line needs two or more finite vertices" }));
    }
    let mut outline = path.clone();
    if closed {
        outline.push((vertices[0], None));
    }
    let edges: Vec<[Vector2; 2]> = outline.windows(2).map(|w| [w[0].0, w[1].0]).collect();
    let crossing = edges.iter().enumerate().any(|(i, a)| {
        edges.iter().enumerate().skip(i + 2).any(|(j, b)| !(closed && i == 0 && j + 1 == edges.len()) && paths_meet(&[(a[0], None), (a[1], None)], &[(b[0], None), (b[1], None)]))
    });
    if crossing || edges.iter().any(|e| e[0] == e[1]) {
        return Err(invalid("a lot line crosses or touches itself"));
    }
    let elevations = vec![0.0; n];
    join_site(doc, site, path, &elevations, MemberKind::LotLine { closed }, meet, layer, member_record, opts, record)
}

/// Removes the parcel segment `segment` the way the application's own
/// deletion does (the entdel capture's d22 pair, `ENTDEL_d22_1.dwg` →
/// `ENTDEL_d22_2.dwg`, the deletion of the lot line `SL-2`, handle
/// `3555`): the segment's record goes, and the two parcels of the faces
/// its start vertex sits on go with it (the capture's three records:
/// parcels 3→1, the site's own record `3553` staying). The walk is the
/// reader's own: the segment's non-zero references name the container
/// (an `AECC_FEATURE_STYLE` object); the members' slots sit at two refs
/// each after the container's elevation points, the faces' parcel slots
/// after them at two refs each, face id to slot in the container's
/// order; the dying faces are the start vertex's two faces (the
/// capture's `322` and the outside face `320` — the outside face's
/// parcel is a real one and goes too). The container is one the crate
/// has no reference-edit re-encode for, so the rebuilt drawing keeps
/// its before bytes.
///
/// THREE named differences stay, each pinned by the proof test
/// (`tests/rt_parcel_segment_delete_cap.rs`):
/// 1. the application rewrites the container `3554` (2067 → 1844
///    bytes: the segment's member slot and the two parcels' slots
///    spliced out, their face ids dropped, the segment's edge id
///    dropped, the neighbour edge's faces renumbered and `next_face`
///    moved) — an AECC *object* repair the crate's object writer has
///    no reference-edit re-encode for, so the rebuilt drawing keeps
///    the before bytes and the container still names the deleted
///    segment back;
/// 2. the application's rewrite of the site's own record `3553` is one
///    byte at 431 (the parsed record agrees) — an app-only body patch
///    the writer does not make, so the rebuilt drawing keeps the
///    before bytes;
/// 3. the network part catalog def node `DFB`'s bytes change in place
///    (57 bytes) without naming anything — another app-only rewrite,
///    so the rebuilt drawing keeps the before bytes.
///
/// Refused, by name: a `segment` that is not a civil record; a record
/// of another class; a non-zero reference naming an object that is not
/// a parcel container, two containers, or no container; a segment the
/// container does not list among its members; a container with vacant
/// slots, without topology, whose face ids miss a dying face, whose
/// dying face's slot is empty, or whose dying face's parcel is the
/// site's own record (never a target); a parcel of another class; and
/// a record (the segment's, a parcel's) that is not one this crate
/// re-encodes bit for bit — nothing is removed or written until every
/// record qualifies (all-or-nothing).
pub fn remove_parcel_segment(doc: &mut CadDocument, segment: Handle) -> Result<(), DxfError> {
    let erased = segment.value();
    let refused = || invalid("the parcel segment is not one this crate removes");
    qualify_civil_removal(doc, segment, "AECC_PARCEL_SEGMENT", "parcel segment")?;
    let seed_refs = match doc.get_entity(segment) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.typed_handles(),
            _ => return Err(refused()),
        },
        _ => return Err(refused()),
    };
    // The segment's non-zero references: the capture's segment names
    // its container twice (hard pointers) and nothing else.
    let mut container = 0u64;
    for (r, _) in seed_refs.iter().filter(|(h, _)| *h != 0) {
        let Some(o) = object(doc, Handle::new(*r)) else {
            return Err(invalid(&format!("the parcel segment names the object {r:X} back and it is not a parcel container")));
        };
        if o.dxf_name != "AECC_FEATURE_STYLE" {
            return Err(invalid(&format!("the parcel segment names the object {r:X} back and it is not a parcel container")));
        }
        if container == 0 {
            container = *r;
        } else if *r != container {
            return Err(invalid("the parcel segment names two containers back"));
        }
    }
    if container == 0 {
        return Err(invalid("the parcel segment names no parcel container back"));
    }
    let o = object(doc, Handle::new(container)).ok_or_else(refused)?.clone();
    let Some(t) = o.topology() else {
        return Err(invalid("the parcel container has no topology"));
    };
    // Slots a removed member left (lone 2s) are not a container this
    // walk reads.
    if !t.vacant_slots.is_empty() {
        return Err(invalid("the parcel container has vacant slots"));
    }
    let refs = o.typed_handles();
    let elev = t.edges.iter().flatten().filter(|v| v.is_elevation_point()).count();
    let Some(member_idx) = (0..t.edges.len()).position(|i| refs.get(elev + 2 * i).map(|r| r.0) == Some(erased)) else {
        return Err(invalid(&format!("the parcel container does not list the segment {erased:X} among its members")));
    };
    // The faces the segment's start vertex sits on are the ones the
    // deletion takes; the outside face among them when it borders the
    // start (the capture's `320`, whose parcel is a real one).
    let Some(start) = t.edges[member_idx].first() else {
        return Err(invalid("the parcel segment has no start vertex"));
    };
    let mut dying: Vec<i32> = [start.faces.0, start.faces.1].iter().copied().filter(|f| *f != 0).collect();
    dying.sort_unstable();
    dying.dedup();
    if dying.is_empty() {
        return Err(invalid("the parcel segment's start vertex sits on no face"));
    }
    let first_face = elev + 2 * t.edges.len();
    let mut parcels: Vec<u64> = Vec::new();
    for f in &dying {
        let Some(k) = t.face_ids.iter().position(|x| x == f) else {
            return Err(invalid(&format!("the face {f} the segment's start vertex sits on is not one the container lists")));
        };
        let Some(h) = refs.get(first_face + 2 * k).map(|r| r.0) else {
            return Err(invalid(&format!("the face {f}'s parcel slot is missing")));
        };
        let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(h)) else {
            return Err(invalid(&format!("the face {f}'s parcel {h:X} was not found")));
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            return Err(invalid(&format!("the face {f}'s parcel {h:X} is not a civil record")));
        };
        if a.dxf_name != "AECC_PARCEL" {
            return Err(invalid(&format!("the face {f}'s parcel {h:X} is not a parcel")));
        }
        // The site's own record (the parcel without a site link, the
        // capture's `3553` on face 1) is never a target.
        if a.parcel_site().is_none() {
            return Err(invalid(&format!("the face {f}'s parcel {h:X} is the site's own record and never a target")));
        }
        parcels.push(h);
    }
    parcels.sort_unstable();
    parcels.dedup();
    if parcels.len() != dying.len() {
        return Err(invalid("two of the segment's faces share one parcel"));
    }
    // All-or-nothing: every record qualifies before anything moves.
    for h in &parcels {
        qualify_civil_removal(doc, Handle::new(*h), "AECC_PARCEL", "parcel")?;
    }
    if doc.remove_entity(segment).is_none() {
        return Err(invalid("the parcel segment was not found"));
    }
    for h in &parcels {
        if doc.remove_entity(Handle::new(*h)).is_none() {
            return Err(invalid("a parcel of the segment's faces was not found"));
        }
    }
    Ok(())
}

/// The standalone parcel-segment record (a decoded lot line) on `site`'s
/// container: [`write_lot_line`]'s record form with the edge id, and —
/// when the oracle record carries a graphic-image section — that section
/// rebuilt from `geometry`: the class-name text at the label point and
/// the extents rectangle walked around its corners (#591/#595's decode;
/// the #665 outline-ring pattern). A record stored without a base curve
/// (geometry `None`) is written without one, as stored. The site's
/// container members are not rebuilt; the record is what the application
/// censuses as `AeccDbLotLine`.
pub fn add_parcel_segment_record(doc: &mut CadDocument, site: Handle, edge: i32, geometry: Option<&crate::classes::aec::civil::ParcelSegmentGeometry>, layer: Option<&str>) -> Result<Handle, DxfError> {
    let (container, _members, _parcels, _line_style, next) = members_of(doc, site)?;
    ungraded(&next)?;
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let graphic = geometry.map(|g| {
        let ring: Vec<Vector3> = g.corners.iter().copied().chain(std::iter::once(g.corners[0])).map(|p| Vector3::new(p.x, p.y, 0.0)).collect();
        graphic_image(PARCEL_GRAPHIC_KIND, "AeccDbLotLine (AeccLand130)", 1, Vector3::new(g.label_point.x, g.label_point.y, 0.0), &[ring])
    });
    write_lot_line(doc, common, edge, container, graphic)
}

/// Joins a new member through `path` to `site`'s container and writes the
/// parcels of the faces it makes: with `meet`, it may cross or touch the
/// site's lot lines and alignments (arcs included): each is split
/// where they meet, the faces they cut are split and the parcels of the
/// parts are written (every parcel's label moves into what is left of its
/// face). `record` writes the member's own record (its entity, edge id and
/// the container). `member_record` gives the member's record handle when
/// the record already exists (a parcel-segment record the file's set
/// carries): the member joins under that handle — the container's edge
/// slots point at it — and `record` is not called. Returns the record and
/// the new parcels.
#[expect(clippy::too_many_arguments, reason = "each argument is a separate part of the site state it reads or updates")]
fn join_site(doc: &mut CadDocument, site: Handle, path: Vec<PathPoint>, elevations: &[f64], kind: MemberKind, meet: bool, layer: Option<&str>, member_record: Option<u64>, opts: &LotLineOptions, record: impl FnOnce(&mut CadDocument, EntityCommon, i32, Handle) -> Result<Handle, DxfError>) -> Result<(Handle, Vec<Handle>), DxfError> {
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let line = EntityCommon {
        handle: member_record.map_or_else(|| doc.allocate_handle(), Handle::new),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    join_site_with(doc, site, line, path, elevations, kind, meet, opts, record)
}

/// [`join_site`] for a member whose record is `line` (its handle and
/// layer, which the parcels it makes take too).
#[expect(clippy::too_many_arguments, reason = "each argument is a separate part of the site state it reads or updates")]
pub(super) fn join_site_as(doc: &mut CadDocument, site: Handle, line: EntityCommon, path: Vec<PathPoint>, elevations: &[f64], kind: MemberKind, meet: bool, record: impl FnOnce(&mut CadDocument, EntityCommon, i32, Handle) -> Result<Handle, DxfError>) -> Result<(Handle, Vec<Handle>), DxfError> {
    join_site_with(doc, site, line, path, elevations, kind, meet, &LotLineOptions::default(), record)
}

/// What a new lot line gives the parcels it makes besides their geometry:
/// their layer (the lot line's own when `None`), their parcel style and
/// their area label style (the drawing's defaults when `None`). The
/// application's create forms pick the three apart from the line's layer
/// (measured: Create Parcels - From objects puts the parcels on C-PROP and
/// their lot lines on C-PROP-LINE, styled "Property" and labelled "Parcel
/// Name").
#[derive(Clone, Debug, Default)]
pub struct LotLineOptions {
    /// The parcels' layer, which must exist.
    pub parcel_layer: Option<String>,
    /// An `AECC_PARCEL_STYLE`.
    pub parcel_style: Option<Handle>,
    /// An area label style (`AECC_LABEL_COLLECTOR_STYLE` of faces).
    pub area_label_style: Option<Handle>,
    /// Attach the line to its parcel as the layout tools' Slide Line,
    /// Swing Line and Free Form do: its angle and its key entry's index (0:
    /// the entry's key, as slide and free form lines have; a swing line's
    /// is 4) (see [`crate::classes::aec::civil::LotLineAttachment`]).
    pub attach: Option<(f64, f64)>,
}

#[expect(clippy::too_many_arguments, reason = "each argument is a separate part of the site state it reads or updates")]
fn join_site_with(doc: &mut CadDocument, site: Handle, line: EntityCommon, path: Vec<PathPoint>, elevations: &[f64], kind: MemberKind, meet: bool, opts: &LotLineOptions, record: impl FnOnce(&mut CadDocument, EntityCommon, i32, Handle) -> Result<Handle, DxfError>) -> Result<(Handle, Vec<Handle>), DxfError> {
    let (layer, layer_handle) = match &opts.parcel_layer {
        Some(name) => (name.clone(), Some(doc.layers.get(name).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?)),
        None => (line.layer.clone(), line.layer_handle),
    };
    let (container, mut members, parcels, line_style, mut next) = members_of(doc, site)?;
    ungraded(&next)?;
    let probe = Member { handle: 0, path: path.clone(), elevations: Vec::new(), elevation_points: Vec::new(), kind, ids: Vec::new(), read: None, closed: false };
    let outline = probe.outline();
    let met = members.iter().filter(|m| paths_meet(&m.outline(), &outline)).map(|m| m.kind).collect::<Vec<_>>();
    if met.iter().any(|k| !meet || (matches!(k, MemberKind::FeatureLine) && !matches!(kind, MemberKind::LotLine { .. }))) {
        return Err(invalid("the line crosses or touches a member it may not meet"));
    }
    // New parcels take the drawing's default parcel style (WC64: the site
    // "Property", its parcels "Basic"), else the site's.
    let style = match opts.parcel_style.map(|h| h.value()).or_else(|| default_style_of(doc, KEY_PARCEL_STYLES)) {
        Some(s) => s,
        None => match doc.get_entity(site) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles().get(6).map_or(0, |r| r.0),
                _ => 0,
            },
            _ => 0,
        },
    };
    let label_style = opts.area_label_style.map(|h| h.value()).or_else(|| PARCEL_AREA_LABELS.iter().find_map(|p| super::labels::default_label_style(doc, *p))).unwrap_or(0);
    let common = |doc: &mut CadDocument| EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.clone(),
        layer_handle,
        ..EntityCommon::default()
    };
    // A lot line crossing a feature line takes the feature line's
    // elevation there, and its stretches between such points and its own
    // points run straight between their elevations (PD20: (50, 25) at
    // 5.5, (50, 0) and (50, 50) at 2.444).
    let (path, elevations) = if matches!(kind, MemberKind::LotLine { .. }) { raised_by_feature_lines(&members, path, elevations) } else { (path, elevations.to_vec()) };
    let n = path.len();
    members.push(Member { handle: line.handle.value(), path, elevations, elevation_points: vec![false; n], kind, ids: Vec::new(), read: None, closed: false });
    // Members without points (profiles, members moved onto the site) take
    // no part in the arrangement.
    let inputs = member_inputs(&members);
    let arrangement = build(&inputs).map_err(invalid)?;
    let faces = arrangement.faces.len();
    // A parcel lies over the faces feature lines split (PD01); a lot line
    // or alignment across such a parcel splits it along its own segments
    // only (PD20).
    let group = face_groups(&arrangement, &members);
    if (1..faces).any(|i| group[i] != i) {
        return join_groups(doc, site, container, &members, &parcels, line_style, next, &arrangement, &group, &met, line, record, style, label_style, common);
    }
    // The earlier parcels: (record, number, face, label).
    let earlier: Vec<(u64, i32, i32, Vector2)> = parcels
        .iter()
        .map(|h| match doc.get_entity(Handle::new(*h)) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.parcel_face().zip(a.parcel_label()).map(|((n, f), l)| (*h, n, f, l)),
                _ => None,
            },
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or_else(|| invalid("a parcel of the site cannot be read"))?;
    // A parcel keeps the face its label lies in; the faces left over get
    // new parcels, the new faces first (WP19, WP20).
    let mut owner: Vec<Option<(u64, i32)>> = vec![None; faces];
    for &(h, number, face, label) in &earlier {
        let face = arrangement.face_number(face).unwrap_or(0);
        let f = if met.is_empty() { Some(face).filter(|f| *f > 0) } else { arrangement.face_at(label, face) };
        let slot = f.and_then(|f| owner.get_mut(f as usize - 1)).filter(|s| s.is_none()).ok_or_else(|| invalid("a parcel's label is in no face of its own"))?;
        *slot = Some((h, number));
    }
    let before = earlier.len() + 1;
    let mut free: Vec<usize> = (1..faces).filter(|i| owner[*i].is_none()).collect();
    free.sort_by_key(|i| (*i < before, *i));
    // Measured: a new parcel takes the automatic counter (12 on a site set
    // to 12), which then moves on.
    let mut number = earlier.iter().map(|e| e.1).max().unwrap_or(0).max(next.counters.map_or(0, |c| c.1 - 1));
    let mut made = Vec::new();
    for i in free {
        let c = common(doc);
        number += 1;
        owner[i] = Some((c.handle.value(), number));
        made.push((c, number, i as i32 + 1));
    }
    count_parcels(&mut next, &owner, number);
    let parcels: Vec<u64> = owner[1.min(faces)..].iter().map(|o| o.map_or(0, |o| o.0)).collect();
    let new_id = *member_edge_ids(&next, members.len()).last().unwrap_or(&1);
    if let Some((angle, index)) = opts.attach {
        let key = next.key.max(next.attachments.iter().map(|a| a.key + 1).max().unwrap_or(1)).max(1);
        let id = next.attachment_next.max(next.attachments.iter().map(|a| a.id + 1).max().unwrap_or(1)).max(1);
        next.attachments.push(crate::classes::aec::civil::LotLineAttachment { id, edge: new_id, angle, key, index: if index > 0.0 { index } else { key as f64 }, key_bits: 0b1_0000_0000_0010_1010 });
        next.attachment_next = id + 1;
        next.key = key + 1;
    }
    let arrangement = write_container(doc, container, site, &members, &parcels, line_style, next)?;
    let segment = record(doc, line, new_id, container)?;
    // The earlier parcels keep their records and numbers; their faces and
    // labels follow the split.
    if !met.is_empty() {
        for (i, o) in owner.iter().enumerate().skip(1) {
            let Some((h, number)) = *o else { continue };
            if made.iter().any(|m| m.0.handle.value() == h) {
                continue;
            }
            let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(h)) else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            let refs = a.typed_handles();
            let (style, label_style) = (refs.get(3).map_or(style, |r| r.0), refs.get(4).map_or(label_style, |r| r.0));
            let common = x.common.clone();
            write_parcel(doc, common, site, number, arrangement.face_ids[i], &arrangement.faces[i].outline(), arrangement.faces[i].label, style, label_style)?;
        }
    }
    let mut out = Vec::new();
    for (c, number, face) in made {
        out.push(write_parcel(doc, c, site, number, arrangement.face_id(face), &arrangement.faces[face as usize - 1].outline(), arrangement.faces[face as usize - 1].label, style, label_style)?);
    }
    Ok((segment, out))
}

/// `path` (straight segments) with a point added where it crosses a
/// feature line of `members`, at the feature line's elevation there.
// ponytail: arcs on either line are left as they are.
fn raised_by_feature_lines(members: &[Member], path: Vec<PathPoint>, elevations: &[f64]) -> (Vec<PathPoint>, Vec<f64>) {
    let straight = |p: &[PathPoint]| p.iter().all(|q| q.1.is_none_or(|b| b == 0.0));
    if !straight(&path) || elevations.len() != path.len() {
        return (path, elevations.to_vec());
    }
    let cross = |a: Vector2, b: Vector2, c: Vector2, d: Vector2| {
        let (r, s) = (b - a, d - c);
        let den = r.cross(&s);
        if den.abs() < 1e-12 {
            return None;
        }
        let (t, u) = ((c - a).cross(&s) / den, (c - a).cross(&r) / den);
        (t > 1e-9 && t < 1.0 - 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u)).then_some((t, u))
    };
    let mut out_path = Vec::new();
    let mut out_z = Vec::new();
    for k in 0..path.len() {
        out_path.push(path[k]);
        out_z.push(elevations[k]);
        let Some(next) = path.get(k + 1) else { break };
        let (a, b) = (path[k].0, next.0);
        let mut hits: Vec<(f64, f64)> = Vec::new();
        for m in members.iter().filter(|m| matches!(m.kind, MemberKind::FeatureLine) && straight(&m.path) && m.elevations.len() == m.path.len()) {
            for j in 0..m.path.len().saturating_sub(1) {
                if let Some((t, u)) = cross(a, b, m.path[j].0, m.path[j + 1].0) {
                    hits.push((t, m.elevations[j] + u * (m.elevations[j + 1] - m.elevations[j])));
                }
            }
        }
        hits.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (t, z) in hits {
            out_path.push((a + (b - a) * t, None));
            out_z.push(z);
        }
    }
    (out_path, out_z)
}

/// The faces of `arrangement` joined across feature lines: the root face
/// index of each face's group (feature lines do not bound parcels).
fn face_groups(arrangement: &Arrangement, members: &[Member]) -> Vec<usize> {
    let mut root: Vec<usize> = (0..arrangement.faces.len()).collect();
    fn find(root: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while root[r] != r {
            r = root[r];
        }
        root[i] = r;
        r
    }
    for (e, m) in arrangement.edges.iter().zip(members.iter().filter(|m| !m.path.is_empty())) {
        if !matches!(m.kind, MemberKind::FeatureLine) {
            continue;
        }
        for v in &e.vertices {
            let (a, b) = (v.faces.0 as usize, v.faces.1 as usize);
            // Face 1 (the outside) joins nothing.
            if a < 2 || b < 2 || a > root.len() || b > root.len() {
                continue;
            }
            let (ra, rb) = (find(&mut root, a - 1), find(&mut root, b - 1));
            if ra != rb {
                root[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    (0..root.len()).map(|i| find(&mut root, i)).collect()
}

/// [`join_site`] where feature lines join faces into groups: each group is
/// one parcel over its faces (`BL 2, BL n, faces`). An earlier parcel keeps
/// the group its label lies in, the groups left over get new parcels; a
/// parcel's label goes to the middle of its outline's extents (inside it;
/// else its first face's label), at the mean elevation of the outline's
/// nodes (PD20: lot line x = 50 across PD01's parcel: two parcels of 2500,
/// labels (25, 25) and (75, 25)).
// ponytail: the application also raises the lot line's nodes to the
// feature line's elevation where they cross and interpolates its other
// nodes along it (PD20: (50, 0) and (50, 50) at 2.444); the writer keeps
// the arrangement's elevations.
#[expect(clippy::too_many_arguments, reason = "each argument is a separate part of the site state it reads or updates")]
fn join_groups(
    doc: &mut CadDocument,
    site: Handle,
    container: Handle,
    members: &[Member],
    parcels: &[u64],
    line_style: u64,
    mut next: NextIds,
    arrangement: &Arrangement,
    group: &[usize],
    met: &[MemberKind],
    line: EntityCommon,
    record: impl FnOnce(&mut CadDocument, EntityCommon, i32, Handle) -> Result<Handle, DxfError>,
    style: u64,
    label_style: u64,
    common: impl Fn(&mut CadDocument) -> EntityCommon,
) -> Result<(Handle, Vec<Handle>), DxfError> {
    let faces = arrangement.faces.len();
    let mut distinct: Vec<u64> = parcels.iter().copied().filter(|h| *h != 0).collect();
    distinct.sort_unstable();
    distinct.dedup();
    let earlier: Vec<(u64, i32, i32, Vector2)> = distinct
        .iter()
        .map(|h| match doc.get_entity(Handle::new(*h)) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.parcel_face().zip(a.parcel_label()).map(|((n, f), l)| (*h, n, f, l)),
                _ => None,
            },
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or_else(|| invalid("a parcel of the site cannot be read"))?;
    let mut owner: Vec<Option<(u64, i32)>> = vec![None; faces];
    for &(h, number, face, label) in &earlier {
        let face = arrangement.face_number(face).unwrap_or(0);
        let f = if met.is_empty() { Some(face).filter(|f| *f > 0) } else { arrangement.face_at(label, face) };
        let slot = f.and_then(|f| owner.get_mut(group[f as usize - 1])).filter(|s| s.is_none()).ok_or_else(|| invalid("a parcel's label is in no face of its own"))?;
        *slot = Some((h, number));
    }
    let mut number = earlier.iter().map(|e| e.1).max().unwrap_or(0).max(next.counters.map_or(0, |c| c.1 - 1));
    let mut made: Vec<EntityCommon> = Vec::new();
    for i in 1..faces {
        if group[i] == i && owner[i].is_none() {
            let c = common(doc);
            number += 1;
            owner[i] = Some((c.handle.value(), number));
            made.push(c);
        }
    }
    count_parcels(&mut next, &owner, number);
    let per_face: Vec<u64> = (1..faces).map(|i| owner[group[i]].map_or(0, |o| o.0)).collect();
    let new_id = *member_edge_ids(&next, members.len()).last().unwrap_or(&1);
    let arrangement = write_container(doc, container, site, members, &per_face, line_style, next)?;
    let segment = record(doc, line, new_id, container)?;
    let mut out = Vec::new();
    for root in (1..faces).filter(|i| group[*i] == *i) {
        let Some((h, number)) = owner[root] else { continue };
        let face_ids: Vec<i32> = (1..faces).filter(|i| group[*i] == root).map(|i| i as i32 + 1).collect();
        let inside = |f: i32| f >= 2 && group.get(f as usize - 1) == Some(&root);
        let mut outline: Vec<i32> = Vec::new();
        for e in &arrangement.edges {
            for (k, v) in e.vertices.iter().enumerate() {
                let Some(next) = e.vertices.get(k + 1) else { continue };
                if inside(v.faces.0) != inside(v.faces.1) {
                    outline.extend([v.node, next.node]);
                }
            }
        }
        outline.sort_unstable();
        outline.dedup();
        let nodes: Vec<(Vector2, f64)> = outline.iter().map(|n| arrangement.nodes[*n as usize - 1]).collect();
        let z = nodes.iter().map(|n| n.1).sum::<f64>() / nodes.len().max(1) as f64;
        let (lo, hi) = nodes.iter().fold((Vector2::new(f64::INFINITY, f64::INFINITY), Vector2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(lo, hi), (p, _)| (Vector2::new(lo.x.min(p.x), lo.y.min(p.y)), Vector2::new(hi.x.max(p.x), hi.y.max(p.y))));
        let middle = Vector2::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
        let mut ids: Vec<i32> = face_ids.iter().map(|f| arrangement.face_id(*f)).collect();
        ids.sort_unstable();
        let label = match arrangement.face_at(middle, face_ids[0]) {
            Some(f) if inside(f) => middle,
            _ => arrangement.faces[root].label,
        };
        match made.iter().position(|c| c.handle.value() == h) {
            Some(k) => out.push(write_parcel_over(doc, made[k].clone(), site, number, &ids, &[], label, z, style, label_style)?),
            None => {
                let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(h)) else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                let refs = a.typed_handles();
                let (style, label_style) = (refs.get(3).map_or(style, |r| r.0), refs.get(4).map_or(label_style, |r| r.0));
                let common = x.common.clone();
                write_parcel_over(doc, common, site, number, &ids, &[], label, z, style, label_style)?;
            }
        }
    }
    Ok((segment, out))
}

/// Adds a parcel on `site` bounded by a closed lot line (a parcel segment)
/// through `vertices` (straight segments; the line closes back to the
/// first vertex), and returns the parcel. The segment joins the site's
/// container and its inside becomes a new face. It must not cross or
/// touch the site's members (see [`add_lot_line`] for lines that do), and
/// the site must be one this crate writes. The parcel takes the site's
/// parcel style and the drawing's default parcel area label style (none
/// without one); the application names it from the style and its number.
pub fn add_parcel(doc: &mut CadDocument, site: Handle, vertices: &[Vector2], layer: Option<&str>) -> Result<Handle, DxfError> {
    let points: Vec<(Vector2, f64)> = vertices.iter().map(|p| (*p, 0.0)).collect();
    let (_, parcels) = add_lot_line_on(doc, site, &points, true, false, layer, None, &LotLineOptions::default(), |doc, common, edge, container| write_lot_line(doc, common, edge, container, None))?;
    parcels.into_iter().next().ok_or_else(|| invalid("the lot line closes no face"))
}

/// [`add_parcel`] for a composed build, where the file's lot-line records
/// come from its own parcel-segment set ([`add_parcel_segment_record`]):
/// the closed lot line still joins the site's container and its inside
/// still becomes the parcel's face, but this adds no `AECC_PARCEL_SEGMENT`
/// record of its own. The oracles carry exactly one record per lot line
/// and a parcel never adds a second record for a boundary the set already
/// carries (Align-2: the parcel boundary IS the file's single segment,
/// 1 parcel, 1 record; Assembly-1a: 102 records for 56 parcels whose
/// faces those 102 bound — only 3 rings are single lot lines; Parcel-2C:
/// 30 records for 11 parcels; Labels-Parcels: 55 for 54).
///
/// `record` is the parcel-segment record the parcel's edge slot in the
/// container adopts — a structural link the caller owns (the handle
/// [`add_parcel_segment_record`] returned, or one from its manifest), not
/// a geometric guess: bounding rectangles match records they do not
/// identify. It must be a parcel segment of `site`'s own container and
/// carry the edge id the container gives the parcel's slot
/// ([`add_parcel_segment_record`]'s `edge` = the parcel's member position,
/// 1-based) — the record keeps the edge id it was written with, and a slot
/// pointing at a record that disagrees with its position is refused. The
/// parcel itself is always written. Returns the parcel.
pub fn add_parcel_without_segment(doc: &mut CadDocument, site: Handle, record: Handle, vertices: &[Vector2], layer: Option<&str>) -> Result<Handle, DxfError> {
    let points: Vec<(Vector2, f64)> = vertices.iter().map(|p| (*p, 0.0)).collect();
    // The site's own container: the adopted record must be one of this
    // site's lot lines.
    let (container, _, _, _, next) = members_of(doc, site)?;
    ungraded(&next)?;
    let adopts = match doc.get_entity(record) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.dxf_name == "AECC_PARCEL_SEGMENT" && a.typed_handles().iter().any(|r| r.0 == container.value()),
            _ => false,
        },
        _ => false,
    };
    if !adopts {
        return Err(invalid("the record is not a parcel segment of this site"));
    }
    // The edge ids must agree before anything is written: the adopted
    // record keeps the edge id it was written with, the container gives
    // the parcel's slot its position (the member count + 1, as `record`
    // gets it in [`join_site`]). A record whose edge id disagrees with
    // the slot it is adopted into would read back as another member's
    // boundary — refuse instead of writing the slot.
    let (_, members, _, _, next) = members_of(doc, site)?;
    let own = match doc.get_entity(record) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.parcel_segment_edge(),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| invalid("the adopted record's edge id cannot be read"))?;
    if own != *member_edge_ids(&next, members.len() + 1).last().unwrap_or(&1) {
        return Err(invalid("the adopted record's edge id does not match its slot in the container"));
    }
    let (_, parcels) = add_lot_line_on(doc, site, &points, true, false, layer, Some(record.value()), &LotLineOptions::default(), |_, _, _, _| Ok(record))?;
    parcels.into_iter().next().ok_or_else(|| invalid("the lot line closes no face"))
}

/// Adds a parcel on `site` bounded by a closed lot line (a parcel
/// segment) through `vertices` (straight segments; the line closes back to
/// the first vertex), the way [`add_parcel`] does, but meeting: the line
/// may cross or touch the site's other lot lines (the same members
/// [`add_lot_line`] may meet — the site's alignments ride along through
/// the same machinery). Each line it meets is split where they meet, the
/// faces they cut are split and the parcels of the parts are written
/// (every parcel's label moves into what is left of its face); the
/// function returns the parcels made. Without a face the ring closes (the
/// ring already lies on the site's members), no parcel is made and the
/// list is empty — the lot line is still on the site, so this is no
/// error: an error here would leave the caller a written member it was
/// told failed. The parcels take the site's parcel style and
/// the drawing's default parcel area label style — the application's
/// create-form constants the other parcel writers carry (WC64: the site
/// "Property", its parcels "Basic").
///
/// This is the writer form for rings that share their boundaries with the
/// parcels already on the site, as a survey's parcel outlines do: it
/// populates one site the way the application's topology engine does
/// instead of refusing every ring that touches a placed member.
pub fn add_parcel_meeting(doc: &mut CadDocument, site: Handle, vertices: &[Vector2], layer: Option<&str>) -> Result<Vec<Handle>, DxfError> {
    let points: Vec<(Vector2, f64)> = vertices.iter().map(|p| (*p, 0.0)).collect();
    let (_, parcels) = add_lot_line_on(doc, site, &points, true, true, layer, None, &LotLineOptions::default(), |doc, common, edge, container| write_lot_line(doc, common, edge, container, None))?;
    Ok(parcels)
}

/// A drawn ring for [`add_parcel_drawn_rings`]: the ring's corners as
/// drawn and the parcel's label point — the two carries of a decoded
/// parcel record (the record's graphic sketches the ring, its label field
/// the point).
#[derive(Clone, Debug)]
pub struct DrawnRing {
    /// The ring's corners, as drawn (straight pieces; the ring closes
    /// back to the first corner).
    pub corners: Vec<Vector2>,
    /// The parcel's label location (a point inside the ring).
    pub label: Vector2,
}

/// Places the DRAWN RINGS of a composed build on `site` and returns their
/// parcels: each ring its own parcel over its own face, the rings
/// overlapping as drawn and NEITHER split into the arrangement's cells
/// NOR refused for touching — the topology form the application itself
/// stores for assembly-phase files (E-2; Assembly-1a: 56 drawn rings,
/// 233 of the 1540 pairs overlapping IN THEIR OWN GEOMETRY — proper edge
/// crossings and vertex containment, not merely their bounding boxes —
/// stored as 56 parcels over 102 lot lines, no cell-splitting; packet G's
/// named closing shape "per-parcel face carry + record reuse").
///
/// - **Record adoption**: `records[r]` is the parcel-segment record ring
///   `r`'s edge slot in the container adopts — a structural link the
///   caller owns (the handle [`add_parcel_segment_record`] returned, or
///   one from its manifest), not a geometric guess: bounding rectangles
///   match records they do not identify. Every ring needs one (a slot
///   may not point at a handle with no record behind it); the record
///   must be a parcel segment of `site`'s own container and carry the
///   edge id the container gives ring `r`'s slot (its member position,
///   1-based) — checked before anything is written. Write the
///   parcel-segment set first (E-1's composition order); no
///   `AECC_PARCEL_SEGMENT` record is written here.
/// - **Per-parcel face carry**: the container's faces are the rings'
///   OWN — each ring arranged alone and carried side by side (see
///   `arrangement::drawn_rings`), not the one arrangement of all members,
///   which would split every crossing into cells. The site's container
///   must therefore have no members yet: the drawn set IS the site's
///   topology form, placed in one call.
/// - **The parcel records**: [`write_parcel`]'s form — number in ring
///   order, one face, the label point as given (a drawn ring's record
///   carries its label; the writer does not re-derive one), the graphic
///   sketching the ring closed. The parcels' handles are allocated
///   BEFORE the container is written — the container's per-face parcel
///   references are soft pointers to them, and a reference to a handle
///   allocated only afterwards would point at nothing. The parcels take
///   the drawing's default parcel style and area label style —
///   [`add_parcel`]'s create-form constants.
pub fn add_parcel_drawn_rings(doc: &mut CadDocument, site: Handle, rings: &[DrawnRing], records: &[Handle], layer: Option<&str>) -> Result<Vec<Handle>, DxfError> {
    if rings.is_empty() {
        return Ok(Vec::new());
    }
    if records.len() != rings.len() {
        return Err(invalid("every drawn ring needs the record its edge slot adopts"));
    }
    let mut paths: Vec<Vec<PathPoint>> = Vec::with_capacity(rings.len());
    for ring in rings {
        let v = &ring.corners;
        let n = v.len();
        let area2: f64 = (0..n).map(|i| v[i].cross(&v[(i + 1) % n])).sum();
        if v.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) || n < 3 || area2.abs() < 1e-9 {
            return Err(invalid("a drawn ring needs three or more finite vertices enclosing an area"));
        }
        let edges: Vec<[Vector2; 2]> = (0..n).map(|i| [v[i], v[(i + 1) % n]]).collect();
        let crossing = edges.iter().enumerate().any(|(i, a)| edges.iter().enumerate().skip(i + 2).any(|(j, b)| !(i == 0 && j + 1 == n) && paths_meet(&[(a[0], None), (a[1], None)], &[(b[0], None), (b[1], None)])));
        if crossing || edges.iter().any(|e| e[0] == e[1]) {
            return Err(invalid("a drawn ring crosses or touches itself"));
        }
        paths.push(v.iter().map(|p| (*p, None)).collect());
    }
    // The site's own container, empty of members: the drawn set is placed
    // in one call, the form a re-read cannot re-derive (the arrangement
    // builder would split the overlaps).
    let (container, members, _parcels, line_style, next) = members_of(doc, site)?;
    ungraded(&next)?;
    if !members.is_empty() {
        return Err(invalid("the drawn rings are placed on the site's empty container — the drawn set is the site's topology form"));
    }
    // The adopted records: structural links the caller names, each a
    // parcel segment of this site's container carrying its slot's edge id
    // (the ring's member position, as `write_container_arranged` numbers
    // them) — every check before anything is written, so a refusal leaves
    // the document untouched.
    for (k, record) in records.iter().enumerate() {
        let adopts = match doc.get_entity(*record) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.dxf_name == "AECC_PARCEL_SEGMENT" && a.typed_handles().iter().any(|r| r.0 == container.value()),
                _ => false,
            },
            _ => false,
        };
        if !adopts {
            return Err(invalid("a record is not a parcel segment of this site"));
        }
        let own = match doc.get_entity(*record) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.parcel_segment_edge(),
                _ => None,
            },
            _ => None,
        }
        .ok_or_else(|| invalid("an adopted record's edge id cannot be read"))?;
        if own != k as i32 + 1 {
            return Err(invalid("an adopted record's edge id does not match its slot in the container"));
        }
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let mut members: Vec<Member> = Vec::with_capacity(rings.len());
    for (k, path) in paths.iter().enumerate() {
        members.push(Member {
            handle: records[k].value(),
            path: path.clone(),
            elevations: vec![0.0; path.len()],
            elevation_points: vec![false; path.len()],
            kind: MemberKind::LotLine { closed: true },
            ids: Vec::new(),
            read: None, closed: false,
        });
    }
    let inputs: Vec<Input<'_>> = member_inputs(&members);
    let arrangement = super::arrangement::drawn_rings(&inputs).map_err(invalid)?;
    // The parcels' handles FIRST: the container's per-face parcel
    // references are soft pointers to the parcel records, which are only
    // written after the container — a pointer to a handle allocated later
    // would point at nothing.
    let parcel_commons: Vec<EntityCommon> = (0..rings.len())
        .map(|_| EntityCommon {
            handle: doc.allocate_handle(),
            owner_handle: doc.header.model_space_block_handle,
            layer: layer.into(),
            layer_handle: Some(layer_handle),
            ..EntityCommon::default()
        })
        .collect();
    let parcels: Vec<u64> = parcel_commons.iter().map(|c| c.handle.value()).collect();
    // New parcels take the drawing's default parcel style (WC64: the site
    // "Property", its parcels "Basic"), else the site's.
    let style = match default_style_of(doc, KEY_PARCEL_STYLES) {
        Some(s) => s,
        None => match doc.get_entity(site) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles().get(6).map_or(0, |r| r.0),
                _ => 0,
            },
            _ => 0,
        },
    };
    let label_style = PARCEL_AREA_LABELS.iter().find_map(|p| super::labels::default_label_style(doc, *p)).unwrap_or(0);
    let arrangement = write_container_arranged(doc, container, site, &members, &parcels, line_style, next, arrangement)?;
    let mut out = Vec::with_capacity(rings.len());
    for (k, ring) in rings.iter().enumerate() {
        let ring3: Vec<Vector3> = ring.corners.iter().copied().chain(std::iter::once(ring.corners[0])).map(|p| Vector3::new(p.x, p.y, 0.0)).collect();
        out.push(write_parcel(doc, parcel_commons[k].clone(), site, k as i32 + 1, arrangement.face_id(k as i32 + 2), &[ring3], ring.label, style, label_style)?);
    }
    Ok(out)
}

/// Adds a lot line (a parcel segment) through `vertices` on `site`, each
/// with the bulge of the segment that starts there (0 for a straight one;
/// positive counterclockwise, the tangent of a quarter of the arc's angle;
/// a closed line's last bulge is the closing segment's), closed back to
/// the first vertex when `closed`, and returns it with the parcels it
/// makes. It may cross and touch the site's other lot lines and its
/// alignments (not its feature lines; arcs included):
/// the lines are split where they meet, as the application splits them, every face the
/// line closes or cuts off becomes a parcel (numbered in the order the
/// faces are made) and the parcel of a face it cuts keeps the part the
/// application gives it. Parcels take the site's parcel style and the
/// drawing's default parcel area label style.
pub fn add_lot_line(doc: &mut CadDocument, site: Handle, vertices: &[(Vector2, f64)], closed: bool, layer: Option<&str>) -> Result<(Handle, Vec<Handle>), DxfError> {
    add_lot_line_with(doc, site, vertices, closed, layer, &LotLineOptions::default())
}

/// [`add_lot_line`] whose parcels take the layer and styles of `opts`
/// (the lot line itself stays on `layer`). A style that is not one of the
/// drawing's parcel styles (or area label styles) is refused.
pub fn add_lot_line_with(doc: &mut CadDocument, site: Handle, vertices: &[(Vector2, f64)], closed: bool, layer: Option<&str>, opts: &LotLineOptions) -> Result<(Handle, Vec<Handle>), DxfError> {
    if let Some(h) = opts.parcel_style {
        object(doc, h).filter(|o| o.dxf_name == "AECC_PARCEL_STYLE").ok_or_else(|| invalid("the parcel style is not a parcel style"))?;
    }
    if let Some(h) = opts.area_label_style {
        object(doc, h).filter(|o| o.dxf_name == "AECC_LABEL_COLLECTOR_STYLE").ok_or_else(|| invalid("the area label style is not a label style"))?;
    }
    add_lot_line_on(doc, site, vertices, closed, true, layer, None, opts, |doc, common, edge, container| write_lot_line(doc, common, edge, container, None))
}

/// Adds a lot line without vertices on `site`, on `layer`: the layout
/// tools' Slide Line and Swing Line write one before their lines (measured:
/// an empty edge with the next edge id, its record ahead of the lines').
/// It makes no parcel and takes no part in the arrangement.
pub fn add_empty_lot_line(doc: &mut CadDocument, site: Handle, layer: Option<&str>) -> Result<Handle, DxfError> {
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let line = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let (container, mut members, parcels, line_style, next) = members_of(doc, site)?;
    ungraded(&next)?;
    members.push(Member { handle: line.handle.value(), path: Vec::new(), elevations: Vec::new(), elevation_points: Vec::new(), kind: MemberKind::LotLine { closed: false }, ids: Vec::new(), read: None, closed: false });
    let edge = *member_edge_ids(&next, members.len()).last().unwrap_or(&1);
    write_container(doc, container, site, &members, &parcels, line_style, next)?;
    write_lot_line(doc, line, edge, container, None)
}

/// A site's alignments (their paths as pieces: start, end, bulge) and its
/// parcels' outer rings (counterclockwise, not closed).
#[derive(Debug, Clone, PartialEq)]
pub struct SiteGeometry {
    pub alignments: Vec<Vec<(Vector2, Vector2, f64)>>,
    pub faces: Vec<(Handle, Vec<Vector2>)>,
}

/// The geometry of `site` as its container arranges it.
pub fn site_geometry(doc: &mut CadDocument, site: Handle) -> Result<SiteGeometry, DxfError> {
    let (_, members, parcels, _, _) = members_of(doc, site)?;
    let arrangement = arrangement_of(&members, 0)?;
    let alignments = members
        .iter()
        .filter(|m| m.kind == MemberKind::Alignment && m.path.len() >= 2)
        .map(|m| m.path.windows(2).map(|w| (w[0].0, w[1].0, w[0].1.unwrap_or(0.0))).collect())
        .collect();
    let mut faces = Vec::new();
    for &h in &parcels {
        let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(h)) else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        let (Some((_, face)), Some(label)) = (a.parcel_face(), a.parcel_label()) else { continue };
        let prefer = arrangement.face_number(face).unwrap_or(0);
        let Some(f) = arrangement.face_at(label, prefer) else { continue };
        let Some(mut ring) = arrangement.faces.get((f - 1) as usize).and_then(|f| f.outline().into_iter().next()) else { continue };
        ring.pop();
        faces.push((Handle::new(h), ring.into_iter().map(|p| Vector2::new(p.x, p.y)).collect()));
    }
    Ok(SiteGeometry { alignments, faces })
}

/// The Information of a parcel style: its name and description, who made
/// and last changed it and when (UTC, seconds since 1970). Measured on the
/// records the application writes: texts 0, 1, 2 and 4, and two 64-bit
/// FILETIMEs near the head of the record (modified, then created).
#[derive(Clone, Debug, PartialEq)]
pub struct StyleInfo {
    pub name: String,
    pub description: String,
    pub created_by: String,
    pub modified_by: String,
    pub created: Option<f64>,
    pub modified: Option<f64>,
}

const FILETIME_UNIX: f64 = 11_644_473_600.0;

/// The bits (counted from the first field, as [`style_record`] gives
/// them) of a style's two FILETIMEs: last modified, then created. They
/// are the style's keyed values 0x1600101F and 0x1600101E, found in its
/// key list; both or neither.
pub(super) fn style_times(o: &ToolsetObject) -> Vec<usize> {
    let (Some((data, start, end)), Some((_, first, _))) = (o.main_stream(), fields_of(o)) else {
        return Vec::new();
    };
    let Some(s) = crate::classes::aec::civil::style::spans(data, start, end) else {
        return Vec::new();
    };
    [0x1600_101F, 0x1600_101E]
        .iter()
        .map(|id| s.keys.iter().find(|k| k.0 == *id && k.3 == k.2 + 64).and_then(|k| k.2.checked_sub(first)))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// The style records whose Information this file reads and writes: parcel
/// styles and the marker styles a parcel style's section names (both open
/// with their collection key, then the same Information strings and
/// FILETIMEs).
const INFO_STYLES: [&str; 3] = ["AECC_PARCEL_STYLE", "AECC_ROADWAYMARKER_STYLE", "AECC_GRADING_STYLE"];

/// The Information string a style's last modifier is in: the fourth in a
/// marker or grading style, the fifth in a parcel style (measured).
fn modifier_index(o: &ToolsetObject) -> usize {
    if o.dxf_name == "AECC_PARCEL_STYLE" { 4 } else { 3 }
}

fn style_record(doc: &CadDocument, style: Handle) -> Option<(&ToolsetObject, Vec<bool>)> {
    let o = object(doc, style).filter(|o| INFO_STYLES.contains(&o.dxf_name.as_str()))?;
    let (data, start, end) = fields_of(o)?;
    Some((o, (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect()))
}

/// A parcel style's (or a marker style's) Information (see [`StyleInfo`]).
pub fn parcel_style_info(doc: &CadDocument, style: Handle) -> Option<StyleInfo> {
    let (o, bits) = style_record(doc, style)?;
    let t = o.decode().strings;
    let at = |k: usize| {
        let v = (0..64).fold(0u64, |v, i| v | (u64::from(bits[k + i]) << ((7 - i % 8) + 8 * (i / 8))));
        v as f64 / 1e7 - FILETIME_UNIX
    };
    let times = style_times(o);
    Some(StyleInfo {
        name: t.first().cloned().unwrap_or_default(),
        description: t.get(1).cloned().unwrap_or_default(),
        created_by: t.get(2).cloned().unwrap_or_default(),
        modified_by: t.get(modifier_index(o)).cloned().unwrap_or_default(),
        modified: times.first().map(|k| at(*k)),
        created: times.get(1).map(|k| at(*k)),
    })
}

pub(super) fn set_time(bits: &mut [bool], k: usize, secs: f64) {
    let v = ((secs + FILETIME_UNIX) * 1e7).round() as u64;
    for i in 0..64 {
        bits[k + i] = v >> ((7 - i % 8) + 8 * (i / 8)) & 1 == 1;
    }
}

/// Writes a parcel style's name and description, as the style's
/// Information edits them: the last modifier becomes `user` at `now` (UTC
/// seconds since 1970). A name another style of the collection has is
/// refused.
pub fn set_parcel_style_info(doc: &mut CadDocument, style: Handle, name: &str, description: &str, user: &str, now: f64) -> Result<(), DxfError> {
    let (o, mut bits) = style_record(doc, style).ok_or_else(|| invalid("not a parcel style this crate writes"))?;
    let collection = o.owner;
    if name.trim().is_empty() {
        return Err(invalid("a style needs a name"));
    }
    if collection_styles(doc, collection).iter().any(|s| s.1 != style && s.0.eq_ignore_ascii_case(name)) {
        return Err(invalid("a style of that name exists"));
    }
    let mut strings = o.decode().strings;
    let modifier = modifier_index(o);
    let refs = refs_of(o).ok_or_else(|| invalid("parcel style references cannot be read"))?;
    if strings.len() < 5 {
        return Err(invalid("not a parcel style this crate writes"));
    }
    strings[0] = name.to_string();
    strings[1] = description.to_string();
    strings[modifier] = user.to_string();
    if let Some(k) = style_times(o).first() {
        set_time(&mut bits, *k, now);
    }
    rewrite_object(doc, style, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    rename_node_child(doc, collection, style, name)
}

/// Sets who made the style `style` (a parcel, marker or grading style): its
/// Summary's Created By, which can be edited; the dates and the last
/// modifier are left as they are.
pub fn set_parcel_style_created_by(doc: &mut CadDocument, style: Handle, created_by: &str) -> Result<(), DxfError> {
    let (o, bits) = style_record(doc, style).ok_or_else(|| invalid("not a parcel style this crate writes"))?;
    let mut strings = o.decode().strings;
    let refs = refs_of(o).ok_or_else(|| invalid("parcel style references cannot be read"))?;
    if strings.len() < 5 {
        return Err(invalid("not a parcel style this crate writes"));
    }
    strings[2] = created_by.to_string();
    rewrite_object(doc, style, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })
}

/// Adds a parcel style (or a marker style) `name` to the collection of the
/// style `source`: a copy of it (its display, design and summary settings) with
/// `description`, made by `created_by` and last changed by `user` at `now`
/// (UTC seconds since 1970). Measured: Copy Current Selection names the
/// copy "<name> [Copy]" and keeps the source's creator; Create New starts
/// from the default style, made by the user, with no description.
pub fn add_parcel_style(doc: &mut CadDocument, source: Handle, name: &str, description: &str, created_by: &str, user: &str, now: f64) -> Result<Handle, DxfError> {
    let (o, mut bits) = style_record(doc, source).ok_or_else(|| invalid("not a parcel style this crate copies"))?;
    let dxf = o.dxf_name.clone();
    let collection = o.owner;
    if name.trim().is_empty() {
        return Err(invalid("a style needs a name"));
    }
    if collection_styles(doc, collection).iter().any(|s| s.0.eq_ignore_ascii_case(name)) {
        return Err(invalid("a style of that name exists"));
    }
    let mut strings = o.decode().strings;
    let modifier = modifier_index(o);
    let refs = refs_of(o).ok_or_else(|| invalid("parcel style references cannot be read"))?;
    let reactors = o.reactors.clone();
    if strings.len() < 5 {
        return Err(invalid("not a parcel style this crate copies"));
    }
    strings[0] = name.to_string();
    strings[1] = description.to_string();
    strings[2] = created_by.to_string();
    strings[modifier] = user.to_string();
    for k in style_times(o) {
        set_time(&mut bits, k, now);
    }
    // The record opens with its key in the collection (BL): the copy takes
    // the next key of the source's range.
    let (data, start, end) = fields_of(o).ok_or_else(|| invalid("parcel style record cannot be read"))?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    let src_id = b.bit_long().ok_or_else(|| invalid("parcel style record cannot be read"))? as u32;
    let skip = b.pos - start;
    let node = read_node(doc, collection).ok_or_else(|| invalid("parcel style collection cannot be read"))?;
    // A marker style's key is a text id (high bit set): the copy keeps
    // the bit, or the application does not list it (measured).
    let range = src_id & 0xFFFF_0000;
    let id = node.children.iter().map(|c| c.0 as u32).filter(|k| *k & 0xFFFF_0000 == range).max().unwrap_or(src_id) + 1;
    let handle = doc.allocate_handle();
    put_object(doc, &dxf, handle, collection, reactors, |w| {
        w.write_bit_long(id as i32);
        bits[skip..].iter().for_each(|b| w.write_bit(*b));
    }, Body { refs, strings })?;
    add_node_child(doc, collection, id as i32, handle, name)?;
    Ok(handle)
}

/// Names the parcel `parcel` (Renumber/Rename Parcels, Rename): the name
/// the record keeps in its third text (measured: "LOT-005" written as
/// `AeccImpFace, "", "LOT-005", ""`). `None` gives the parcel back its
/// style's name template. The description stays.
pub fn set_parcel_name(doc: &mut CadDocument, parcel: Handle, name: Option<&str>) -> Result<(), DxfError> {
    let mut p = parcel_properties(doc, parcel).ok_or_else(|| invalid("not a parcel this crate writes"))?;
    p.name = name.map(str::to_string);
    set_parcel_properties(doc, parcel, &p)
}

/// A parcel's Information properties (the Properties palette's
/// Information rows): its style and area label style (its fourth and
/// fifth references), its own name (`None` while its style's name
/// template names it), its description, whether its area label is pinned
/// and whether it shows tooltips.
#[derive(Debug, Clone, PartialEq)]
pub struct ParcelProperties {
    pub style: Handle,
    pub area_label_style: Handle,
    pub name: Option<String>,
    pub description: String,
    pub pinned: bool,
    pub show_tooltips: bool,
}

/// The class head word (the sixth long) bit that shows tooltips
/// (measured: ShowToolTip false writes 0x10025F04 as 0x00025F04).
const SHOW_TOOLTIPS: i32 = 0x1000_0000;

/// The Information properties of `parcel`; `None` for a record that is
/// not a parcel this crate reads.
pub fn parcel_properties(doc: &CadDocument, parcel: Handle) -> Option<ParcelProperties> {
    let a = super::network::aec_entity(doc, parcel).filter(|a| a.dxf_name == "AECC_PARCEL" && a.parcel_site().is_some())?;
    let (data, start, end) = a.main_stream()?;
    let at = crate::classes::aec::civil::parcel_fields_offset(data, start, end)?;
    let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
    b.pos = at;
    b.bit_long()?;
    for _ in 0..6 {
        b.bit_double()?;
    }
    let word = b.bit_long()?;
    let mut strings = a.decode().strings;
    (strings.first().map(String::as_str) == Some("AeccImpFace") && strings.len() >= 3).then_some(())?;
    if a.parcel_has_address() {
        strings.pop();
    }
    let refs = a.typed_handles();
    let (name, description) = if strings.len() >= 4 { (Some(strings[2].clone()), strings[3].clone()) } else { (None, strings.get(2).cloned().unwrap_or_default()) };
    let mut h = crate::classes::aec::civil::bits::Bits::new(data, start, end);
    for _ in 0..5 {
        h.bit_long()?;
    }
    let head = h.bit_long()?;
    Some(ParcelProperties {
        style: Handle::new(refs.get(3).map_or(0, |r| r.0)),
        area_label_style: Handle::new(refs.get(4).map_or(0, |r| r.0)),
        name: name.filter(|n| !n.is_empty()),
        description,
        pinned: word & 0x80 != 0,
        show_tooltips: head & SHOW_TOOLTIPS != 0,
    })
}

/// Writes `parcel`'s Information properties. Measured: an own name keeps
/// `AeccImpFace, "", name, description`, a templated name
/// `AeccImpFace, "", description` (the address after them); pinning the
/// area label writes the label location into the 3BD before it and adds
/// 0x80 to the word after it; an own name adds 0x20 to that word (80
/// templated, 112 named).
pub fn set_parcel_properties(doc: &mut CadDocument, parcel: Handle, p: &ParcelProperties) -> Result<(), DxfError> {
    let refused = || invalid("not a parcel this crate writes");
    parcel_properties(doc, parcel).ok_or_else(refused)?;
    let address = parcel_info(doc, parcel).and_then(|i| i.address);
    let a = super::network::aec_entity(doc, parcel).ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let at = crate::classes::aec::civil::parcel_fields_offset(data, start, end).ok_or_else(refused)?;
    let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
    b.pos = at;
    let number = b.bit_long().ok_or_else(refused)?;
    for _ in 0..3 {
        b.bit_double().ok_or_else(refused)?;
    }
    let label = [b.bit_double().ok_or_else(refused)?, b.bit_double().ok_or_else(refused)?, b.bit_double().ok_or_else(refused)?];
    let word = b.bit_long().ok_or_else(refused)?;
    let rest = b.pos;
    // ponytail: unpinning writes 0, 0, 0 (the never-pinned form); the
    // application's own unpin was not captured.
    let pinned = if p.pinned { label } else { [0.0; 3] };
    let word = if p.pinned { word | 0x80 } else { word & !0x80 };
    let named = p.name.as_deref().is_some_and(|n| !n.is_empty());
    let word = if named { word | 0x20 } else { word & !0x20 };
    let mut strings = vec!["AeccImpFace".to_string(), String::new()];
    strings.extend(p.name.clone().filter(|n| !n.is_empty()));
    strings.push(p.description.clone());
    strings.extend(address);
    let mut refs: Vec<Ref> = a.typed_handles().into_iter().map(super::network::typed).collect();
    if refs.len() < 5 {
        return Err(refused());
    }
    refs[3].1 = p.style.value();
    refs[4].1 = p.area_label_style.value();
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(parcel).ok_or_else(refused)?.common().clone();
    // The class head's word after its six longs and a bit is the own
    // name's text id (measured: 0x80000B0A while named "PNAME", 0 once the
    // template names it again).
    let mut h = crate::classes::aec::civil::bits::Bits::new(data, start, end);
    for _ in 0..5 {
        h.bit_long().ok_or_else(refused)?;
    }
    let head_at = h.pos;
    let head_word = h.bit_long().ok_or_else(refused)?;
    let head_end = h.pos;
    let head_word = if p.show_tooltips { head_word | SHOW_TOOLTIPS } else { head_word & !SHOW_TOOLTIPS };
    h.bit().ok_or_else(refused)?;
    let id_at = h.pos;
    let old_id = h.bit_long().ok_or_else(refused)?;
    let id_end = h.pos;
    let id = match &p.name {
        Some(n) if !n.is_empty() && old_id != 0 => old_id,
        Some(n) if !n.is_empty() => next_parcel_name_id(doc),
        _ => 0,
    };
    let bit = |p: usize| data[p / 8] >> (7 - p % 8) & 1 == 1;
    let lead: Vec<bool> = (start..head_at).map(bit).collect();
    let flag: Vec<bool> = (head_end..id_at).map(bit).collect();
    let head: Vec<bool> = (id_end..at).map(bit).collect();
    let tail: Vec<bool> = (rest..end).map(bit).collect();
    put_entity(doc, &dxf, common, |w| {
        lead.iter().for_each(|b| w.write_bit(*b));
        w.write_bit_long(head_word);
        flag.iter().for_each(|b| w.write_bit(*b));
        w.write_bit_long(id);
        head.iter().for_each(|b| w.write_bit(*b));
        w.write_bit_long(number);
        pinned.iter().chain(label.iter()).for_each(|v| w.write_bit_double(*v));
        w.write_bit_long(word);
        tail.iter().for_each(|b| w.write_bit(*b));
    }, Body { refs, strings })
    .map(|_| ())
}

/// A text id for a parcel's own name: past every other parcel's (the
/// application numbers them from its session's text table; any unused id
/// reads).
fn next_parcel_name_id(doc: &CadDocument) -> i32 {
    let used = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL" => {
                    let (data, start, end) = a.main_stream()?;
                    let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
                    for _ in 0..6 {
                        b.bit_long()?;
                    }
                    b.bit()?;
                    b.bit_long()
                }
                _ => None,
            },
            _ => None,
        })
        .filter(|id| *id as u32 & 0x8000_0000 != 0)
        .map(|id| id as u32 & 0x7FFF_FFFF)
        .max()
        .unwrap_or(0x100);
    (0x8000_0000u32 | (used + 1)) as i32
}

/// A parcel's Address and Tax ID keys (measured: the API's `Address` and
/// `TaxId`; a parcel without them has neither key).
const KEY_PARCEL_TAX_ID: u32 = 0x0100_800F;
const KEY_PARCEL_ADDRESS: u32 = 0x0400_8004;
/// The order the parcel's keys take (measured: 0x0D00800A, the Tax ID,
/// 0x02008022, the address, 0x0200800B).
const PARCEL_KEY_ORDER: [u32; 5] = [0x0D00_800A, KEY_PARCEL_TAX_ID, 0x0200_8022, KEY_PARCEL_ADDRESS, 0x0200_800B];

/// A parcel's Address (its last text, while its address key is there) and
/// Tax ID.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParcelInfo {
    pub address: Option<String>,
    pub tax_id: Option<i32>,
}

/// The Address and Tax ID of `parcel`; `None` for a record that is not a
/// parcel this crate reads.
pub fn parcel_info(doc: &CadDocument, parcel: Handle) -> Option<ParcelInfo> {
    use crate::classes::aec::civil::alignment::KeyValue;
    let a = super::network::aec_entity(doc, parcel).filter(|a| a.dxf_name == "AECC_PARCEL" && a.parcel_site().is_some())?;
    let (data, start, end) = a.main_stream()?;
    let (_, keys, _) = site_keys(data, start, end)?;
    let has = |k: u32| keys.iter().find(|e| e.0 == k).map(|e| &e.1);
    Some(ParcelInfo {
        address: has(KEY_PARCEL_ADDRESS).and_then(|_| a.decode().strings.last().cloned()),
        tax_id: match has(KEY_PARCEL_TAX_ID) {
            Some(KeyValue::Long(v)) => Some(*v),
            _ => None,
        },
    })
}

/// Writes `parcel`'s Address and Tax ID (as the API's `Address` and `TaxId`
/// write them): each key is added where it is missing, the address text
/// after the parcel's own texts.
pub fn set_parcel_info(doc: &mut CadDocument, parcel: Handle, address: &str, tax_id: i32) -> Result<(), DxfError> {
    write_parcel_info(doc, parcel, Some(address), Some(tax_id))
}

/// Writes the Address and Tax ID keys of `parcel` that are given, and
/// drops the ones that are not (the API sets each on its own: an address
/// alone keeps no Tax ID key, a Tax ID alone no address).
fn write_parcel_info(doc: &mut CadDocument, parcel: Handle, address: Option<&str>, tax_id: Option<i32>) -> Result<(), DxfError> {
    use crate::classes::aec::civil::alignment::KeyValue;
    let refused = || invalid("not a parcel this crate writes");
    let before = parcel_info(doc, parcel).ok_or_else(refused)?;
    let a = super::network::aec_entity(doc, parcel).ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let (at, keys, after) = site_keys(data, start, end).ok_or_else(refused)?;
    let run = |from: usize, to: usize| (from..to).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect::<Vec<bool>>();
    let encode = |keys: &[(u32, KeyValue)]| {
        use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
        let mut w = DwgMergedWriter::new(crate::io::dwg::DwgVersion::AC24, crate::types::DxfVersion::AC1032);
        for (k, v) in keys {
            super::super::labels::write_key(&mut w, *k, v);
        }
        let bytes = w.main().to_bytes_snapshot();
        (0..w.main().position_in_bits() as usize).map(|i| bytes[i / 8] >> (7 - i % 8) & 1 == 1).collect::<Vec<bool>>()
    };
    (encode(&keys) == run(at, after)).then_some(()).ok_or_else(|| invalid("the parcel's keys do not re-encode bit for bit"))?;
    let mut edited: Vec<(u32, KeyValue)> = keys.into_iter().filter(|k| k.0 != KEY_PARCEL_TAX_ID && k.0 != KEY_PARCEL_ADDRESS).collect();
    let given = [tax_id.map(|t| (KEY_PARCEL_TAX_ID, KeyValue::Long(t))), address.map(|_| (KEY_PARCEL_ADDRESS, KeyValue::None))];
    for (key, value) in given.into_iter().flatten() {
        let rank = |k: u32| PARCEL_KEY_ORDER.iter().position(|o| *o == k);
        let mine = rank(key).unwrap_or(usize::MAX);
        let at = edited.iter().position(|e| rank(e.0).is_some_and(|r| r > mine)).unwrap_or(edited.len());
        edited.insert(at, (key, value));
    }
    (edited.len() < 256).then_some(()).ok_or_else(refused)?;
    // The key count is the head's last 8 bits.
    let mut bits = run(start, at - 8);
    bits.extend((0..8).rev().map(|i| edited.len() >> i & 1 == 1));
    bits.extend(encode(&edited));
    bits.extend(run(after, end));
    let mut strings = a.decode().strings;
    if before.address.is_some() {
        strings.pop();
    }
    if let Some(address) = address {
        strings.push(address.to_string());
    }
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(super::network::typed).collect();
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(parcel).ok_or_else(refused)?.common().clone();
    put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings }).map(|_| ())
}

/// Renumbers the parcels `order` of `site` from `start` by `increment`, as
/// the Renumber/Rename tool does along its path: a parcel taking a number
/// another parcel of the site has gives that one its old number (measured:
/// 50 renumbered to 51 left 51's parcel 50).
/// The site's counters (measured on four parcels 1 to 4, next automatic 5):
/// a next manual number of 1 stays 1 and leaves the automatic one (10, 11
/// from 10; 20, 21 from 20; 1 onto a number in use). Any other next manual
/// number becomes the one after the last given (50 → 54 for all four from
/// 50, 50 → 61 for one from 60), and the next automatic number goes back
/// one when the number below it is no longer used (5 → 4 when parcel 4 was
/// renumbered, alone or with others; 5 when parcel 1 was).
/// Parcel unions are not renumbered.
pub fn renumber_parcels(doc: &mut CadDocument, site: Handle, order: &[Handle], start: i32, increment: i32) -> Result<(), DxfError> {
    let (container, members, parcels, line_style, mut next) = members_of(doc, site)?;
    struct P {
        h: u64,
        number: i32,
        face: i32,
        label: Vector2,
        style: u64,
        label_style: u64,
        common: EntityCommon,
    }
    let mut info: Vec<P> = Vec::new();
    for h in parcels.iter().copied().filter(|h| *h != 0) {
        if info.iter().any(|p| p.h == h) {
            continue;
        }
        let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(h)) else { return Err(invalid("a parcel of the site cannot be read")) };
        let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("a parcel of the site cannot be read")) };
        let Some(((number, face), label)) = a.parcel_face().zip(a.parcel_label()) else {
            if order.iter().any(|o| o.value() == h) {
                return Err(invalid("a parcel union is not renumbered"));
            }
            continue;
        };
        let refs = a.typed_handles();
        info.push(P { h, number, face, label, style: refs.get(3).map_or(0, |r| r.0), label_style: refs.get(4).map_or(0, |r| r.0), common: x.common.clone() });
    }
    let mut numbers: Vec<(u64, i32)> = info.iter().map(|p| (p.h, p.number)).collect();
    let mut n = start;
    for h in order {
        let at = numbers.iter().position(|x| x.0 == h.value()).ok_or_else(|| invalid("not a parcel of the site"))?;
        let old = numbers[at].1;
        if let Some(o) = numbers.iter().position(|x| x.1 == n && x.0 != h.value()) {
            numbers[o].1 = old;
        }
        numbers[at].1 = n;
        n += increment;
    }
    let (manual, auto) = next.counters.unwrap_or((1, info.len() as i32 + 1));
    if manual != 1 {
        let freed = |k: i32| info.iter().any(|p| p.number == k) && !numbers.iter().any(|x| x.1 == k);
        next.counters = Some((n, if freed(auto - 1) { auto - 1 } else { auto }));
    }
    let mut sorted = numbers.clone();
    sorted.sort_unstable();
    next.numbers = sorted.iter().map(|x| x.1).collect();
    let arrangement = write_container(doc, container, site, &members, &parcels, line_style, next)?;
    for p in info {
        let number = numbers.iter().find(|x| x.0 == p.h).map_or(p.number, |x| x.1);
        if number == p.number {
            continue;
        }
        let f = arrangement.face_number(p.face).ok_or_else(|| invalid("a parcel's face is not in the site"))? as usize;
        // The record is written anew from its face: its Information
        // properties and its Address and Tax ID keys go back on it
        // (measured: the API's Number keeps them, an address alone stays
        // alone).
        let properties = parcel_properties(doc, Handle::new(p.h));
        let keys = parcel_info(doc, Handle::new(p.h)).unwrap_or_default();
        let h = write_parcel(doc, p.common, site, number, arrangement.face_ids[f - 1], &arrangement.faces[f - 1].outline(), p.label, p.style, p.label_style)?;
        if let Some(properties) = properties {
            set_parcel_properties(doc, h, &properties)?;
        }
        if keys.address.is_some() || keys.tax_id.is_some() {
            write_parcel_info(doc, h, keys.address.as_deref(), keys.tax_id)?;
        }
    }
    Ok(())
}

/// The styles a parcel create form offers and the ones it starts on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParcelStyleChoices {
    /// The drawing's parcel styles, by name in the collection's order.
    pub parcel_styles: Vec<(String, Handle)>,
    /// The parcel area label styles.
    pub area_label_styles: Vec<(String, Handle)>,
    /// The parcel line (straight segment) label styles.
    pub line_label_styles: Vec<(String, Handle)>,
    /// The parcel curve segment label styles.
    pub curve_label_styles: Vec<(String, Handle)>,
    /// The ones the command's settings give (the settings node named after
    /// the command, then the nodes it inherits from).
    pub parcel_style: Option<Handle>,
    pub area_label_style: Option<Handle>,
    pub line_label_style: Option<Handle>,
    pub curve_label_style: Option<Handle>,
}

/// The styles a style collection node holds, by name in its order: a child
/// keyed by a text id takes the collection's name for it, one keyed by a
/// number (the collection's default) its record's own first text. A style
/// listed twice (the default is also named) is listed once.
pub(super) fn collection_styles(doc: &CadDocument, collection: Handle) -> Vec<(String, Handle)> {
    let Some(node) = read_node(doc, collection) else { return Vec::new() };
    let text = |k: i32| k as u32 & 0x8000_0000 != 0;
    let mut names = node.names.iter();
    let mut out: Vec<(String, Handle)> = Vec::new();
    for (key, h) in &node.children {
        let name = if text(*key) { names.next().cloned() } else { object(doc, Handle::new(*h)).and_then(|o| o.decode().strings.into_iter().next()) };
        if *h == 0 || out.iter().any(|o| o.1.value() == *h) {
            continue;
        }
        out.push((name.unwrap_or_default(), Handle::new(*h)));
    }
    out
}

/// The style lists of a parcel create form (Create Parcels - From objects,
/// Create Parcels - Layout) and the styles `command`'s settings give: the
/// parcel styles of the style tree, and the parcel label root's three
/// collections — area, line and curve label styles, in that order
/// (measured: the root lists "Name Area & Perimeter"/"Parcel Name", then
/// "Bearing over Distance", then "Delta over Length and Radius"). The
/// settings of `AeccCreateParcelFromObjects` inherit `AeccParcel`'s:
/// "Property", "Parcel Name", "Bearing over Distance" and "Delta over Length
/// and Radius" in the metric template.
pub fn parcel_style_choices(doc: &CadDocument, command: &str) -> ParcelStyleChoices {
    let mut out = ParcelStyleChoices::default();
    let tree = root_node(doc, KEY_STYLES).and_then(|n| read_node(doc, n));
    if let Some(head) = tree.as_ref().and_then(|t| t.children.iter().find(|c| c.0 == KEY_PARCEL_STYLES)) {
        // The collection also holds tree nodes of its own; only its style
        // records are styles to pick.
        out.parcel_styles = collection_styles(doc, Handle::new(head.1))
            .into_iter()
            .filter(|s| object(doc, s.1).is_some_and(|o| o.dxf_name == "AECC_PARCEL_STYLE"))
            .collect();
    }
    let labels = tree.as_ref().and_then(|t| t.children.iter().find(|c| c.0 == super::labels::KEY_LABELS)).and_then(|c| read_node(doc, Handle::new(c.1)));
    if let Some(root) = labels.and_then(|l| l.children.iter().find(|c| c.0 == KEY_PARCEL_STYLES).map(|c| c.1)).and_then(|h| read_node(doc, Handle::new(h))) {
        let lists: Vec<Vec<(String, Handle)>> = root.children.iter().filter(|c| c.1 != 0).map(|c| collection_styles(doc, Handle::new(c.1))).collect();
        let mut lists = lists.into_iter();
        out.area_label_styles = lists.next().unwrap_or_default();
        out.line_label_styles = lists.next().unwrap_or_default();
        out.curve_label_styles = lists.next().unwrap_or_default();
    }
    // The settings chain: the command's node, then its owners.
    let node = |a: &ToolsetObject| a.dxf_name == "AECC_SETTINGS_NODE";
    let mut at = doc.objects.values().find_map(|o| match o {
        crate::objects::ObjectType::Civil(a) if node(a) && a.decode().strings.first().is_some_and(|s| s == command) => Some(a),
        _ => None,
    });
    let pick = |list: &[(String, Handle)], handles: &[u64]| handles.iter().find_map(|h| list.iter().find(|s| s.1.value() == *h).map(|s| s.1));
    while let Some(a) = at {
        let handles = a.decode().handles;
        out.parcel_style = out.parcel_style.or_else(|| pick(&out.parcel_styles, &handles));
        out.area_label_style = out.area_label_style.or_else(|| pick(&out.area_label_styles, &handles));
        out.line_label_style = out.line_label_style.or_else(|| pick(&out.line_label_styles, &handles));
        out.curve_label_style = out.curve_label_style.or_else(|| pick(&out.curve_label_styles, &handles));
        at = object(doc, a.owner).filter(|o| node(o));
    }
    out
}

/// The bits, references and texts of a record (what the site update
/// writers' qualification compares).
#[derive(PartialEq, Debug)]
struct RecordState {
    bits: String,
    refs: Vec<(u64, u8)>,
    texts: Vec<String>,
}

/// The class body bits of a record as `0`/`1`.
fn bit_run(data: &[u8], start: usize, end: usize) -> String {
    let mut bits = String::with_capacity(end - start);
    for p in start..end {
        bits.push(char::from(b'0' + ((data[p / 8] >> (7 - p % 8)) & 1)));
    }
    bits
}

/// A site record's state.
fn entity_state(doc: &CadDocument, handle: Handle) -> Option<RecordState> {
    let a = super::network::aec_entity(doc, handle)?;
    let (data, start, end) = a.main_stream()?;
    Some(RecordState { bits: bit_run(data, start, end), refs: a.typed_handles(), texts: a.decode().strings })
}

/// The node of the sites' state.
fn node_state(doc: &CadDocument, handle: Handle) -> Option<RecordState> {
    let o = object(doc, handle)?;
    let (data, start, end) = fields_of(o)?;
    Some(RecordState { bits: bit_run(data, start, end), refs: o.typed_handles(), texts: o.decode().strings })
}

/// Writes the site record `handle` back over its own handle with `edit`
/// applied to its texts: the record's class body bits, references, class
/// name, handle, layer and graphic data stand.
fn rewrite_site_record(doc: &mut CadDocument, handle: Handle, edit: impl FnOnce(&mut [String])) -> Result<(), DxfError> {
    let refused = || invalid("the site's record is not one this crate writes");
    let a = super::network::aec_entity(doc, handle).filter(|a| a.dxf_name == "AECC_PARCEL").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut strings = a.decode().strings;
    (strings.first().map(String::as_str) == Some("AeccImpFace") && strings.len() >= 4)
        .then_some(())
        .ok_or_else(|| invalid("the site's record does not keep its name and description in the record's text slots"))?;
    edit(&mut strings);
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(handle).ok_or_else(refused)?.common().clone();
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(super::network::typed).collect();
    put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    Ok(())
}

/// The record keys of a site's settings (see [`SiteSettings`]).
const KEY_SITE_DISPLAY: u32 = 0x0D00_800A;
const KEY_SITE_TESSELLATION: u32 = 0x0200_8022;
const KEY_SITE_ELEVATION: u32 = 0x0200_800B;

/// A site's settings (its Site Properties): how its members show in 3D,
/// the tessellation of its curves, the layers of its construction
/// geometry and its parcel numbering. Measured on sites the application
/// made: the record keys 0x0D00800A (BL, 1 to flatten), 0x0200800B (BD
/// elevation) and 0x02008022 (BD mid-ordinate distance); the record's
/// first three references are the spiral, arc and line layers; the
/// counters sit in the container (see
/// [`crate::classes::aec::civil::ToolsetObject::parcel_counters`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SiteSettings {
    /// Flatten to `elevation` (else the members keep their elevations).
    pub flatten: bool,
    pub elevation: f64,
    /// Curve tessellation: the mid-ordinate distance.
    pub tessellation: f64,
    pub line_layer: Handle,
    pub arc_layer: Handle,
    pub spiral_layer: Handle,
    pub next_manual: i32,
    pub next_auto: i32,
}

/// A record's keys as (key, value) pairs.
type RecordKeys = Vec<(u32, crate::classes::aec::civil::alignment::KeyValue)>;

/// The site record's keys: where they start (after their count), the
/// keys, and where they end.
fn site_keys(data: &[u8], start: usize, end: usize) -> Option<(usize, RecordKeys, usize)> {
    let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
    for _ in 0..6 {
        b.bit_long()?;
    }
    b.bit()?;
    b.bit_long()?;
    b.bits_value(3)?;
    let n = b.bits_value(8)?;
    let at = b.pos;
    let keys = (0..n).map(|_| crate::classes::aec::civil::alignment::read_key(&mut b)).collect::<Option<Vec<_>>>()?;
    Some((at, keys, b.pos))
}

/// The settings of `site` (see [`SiteSettings`]); `None` for a record
/// that is not a site or does not read.
pub fn site_settings(doc: &CadDocument, site: Handle) -> Option<SiteSettings> {
    use crate::classes::aec::civil::alignment::KeyValue;
    let a = super::network::aec_entity(doc, site).filter(|a| a.dxf_name == "AECC_PARCEL" && a.parcel_site().is_none())?;
    let (data, start, end) = a.main_stream()?;
    let (_, keys, _) = site_keys(data, start, end)?;
    let key = |k: u32| keys.iter().find(|e| e.0 == k).map(|e| &e.1);
    let refs = a.typed_handles();
    let layer = |i: usize| Handle::new(refs.get(i).map_or(0, |r| r.0));
    let counters = object(doc, Handle::new(refs.get(5)?.0)).and_then(|o| o.parcel_counters()).unwrap_or((1, 1));
    Some(SiteSettings {
        flatten: matches!(key(KEY_SITE_DISPLAY), Some(KeyValue::Long(v)) if *v != 0),
        elevation: match key(KEY_SITE_ELEVATION) { Some(KeyValue::Double(v)) => *v, _ => 0.0 },
        tessellation: match key(KEY_SITE_TESSELLATION) { Some(KeyValue::Double(v)) => *v, _ => 0.1 },
        spiral_layer: layer(0),
        arc_layer: layer(1),
        line_layer: layer(2),
        next_manual: counters.0,
        next_auto: counters.1,
    })
}

/// Sets `site`'s settings (see [`SiteSettings`]): the record's keys and
/// layer references, and (when they change) the counters in its
/// container. The record qualifies first (it re-encodes bit for bit, its
/// keys included), so a refusal leaves the drawing as it was.
pub fn set_site_settings(doc: &mut CadDocument, site: Handle, settings: &SiteSettings) -> Result<(), DxfError> {
    use crate::classes::aec::civil::alignment::KeyValue;
    if !settings.elevation.is_finite() || settings.tessellation.is_nan() || settings.tessellation <= 0.0 || settings.next_manual < 1 || settings.next_auto < 1 {
        return Err(invalid("the elevation must be finite, the tessellation positive and the counters from 1"));
    }
    let before = site_settings(doc, site).ok_or_else(|| invalid("the record is not a site this crate reads"))?;
    qualifies_site_record(doc, site)?;
    let refused = || invalid("the site's record is not one this crate writes");
    let a = super::network::aec_entity(doc, site).ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let (at, keys, after) = site_keys(data, start, end).ok_or_else(refused)?;
    let run = |from: usize, to: usize| (from..to).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect::<Vec<bool>>();
    let (head, tail) = (run(start, at), run(after, end));
    let encode = |keys: &[(u32, KeyValue)]| {
        use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
        let mut w = DwgMergedWriter::new(crate::io::dwg::DwgVersion::AC24, crate::types::DxfVersion::AC1032);
        for (k, v) in keys {
            super::super::labels::write_key(&mut w, *k, v);
        }
        let bytes = w.main().to_bytes_snapshot();
        (0..w.main().position_in_bits() as usize).map(|i| bytes[i / 8] >> (7 - i % 8) & 1 == 1).collect::<Vec<bool>>()
    };
    // The keys as read must encode as they are.
    (encode(&keys) == run(at, after)).then_some(()).ok_or_else(|| invalid("the site's keys do not re-encode bit for bit"))?;
    let edited: Vec<(u32, KeyValue)> = keys
        .into_iter()
        .map(|(k, v)| match k {
            KEY_SITE_DISPLAY => (k, KeyValue::Long(i32::from(settings.flatten))),
            KEY_SITE_ELEVATION => (k, KeyValue::Double(settings.elevation)),
            KEY_SITE_TESSELLATION => (k, KeyValue::Double(settings.tessellation)),
            _ => (k, v),
        })
        .collect();
    let mut bits = head;
    bits.extend(encode(&edited));
    bits.extend(tail);
    let mut refs: Vec<Ref> = a.typed_handles().into_iter().map(super::network::typed).collect();
    for (i, layer) in [settings.spiral_layer, settings.arc_layer, settings.line_layer].into_iter().enumerate() {
        if let Some(r) = refs.get_mut(i) {
            *r = hard_pointer(layer.value());
        }
    }
    let strings = a.decode().strings;
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(site).ok_or_else(refused)?.common().clone();
    put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    if (before.next_manual, before.next_auto) != (settings.next_manual, settings.next_auto) {
        let (container, members, parcels, style, mut next) = members_of(doc, site)?;
        next.counters = Some((settings.next_manual, settings.next_auto));
        write_container(doc, container, site, &members, &parcels, style, next)?;
    }
    Ok(())
}

/// Writes the node of the sites `handle` back over its own handle with
/// `edit` applied to its texts: the node's class body bits, references
/// and class name stand.
fn rewrite_site_node(doc: &mut CadDocument, handle: Handle, edit: impl FnOnce(&mut [String])) -> Result<(), DxfError> {
    let refused = || invalid("the node of sites is not one this crate writes");
    let o = object(doc, handle).ok_or_else(refused)?;
    let (data, start, end) = fields_of(o).ok_or_else(refused)?;
    let mut strings = o.decode().strings;
    edit(&mut strings);
    let owner = o.owner;
    let reactors = o.reactors.clone();
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let refs: Vec<Ref> = o.typed_handles().into_iter().map(super::network::typed).collect();
    put_object(doc, "AECC_PARCEL_NODE", handle, owner, reactors, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    Ok(())
}

/// Qualifies the site record `handle`: re-writing it with its own texts
/// must read back bit for bit (so the record is one this crate
/// reproduces exactly, and a refusal so far has written nothing).
fn qualifies_site_record(doc: &mut CadDocument, handle: Handle) -> Result<(), DxfError> {
    let before = entity_state(doc, handle).ok_or_else(|| invalid("the site's record is not one this crate reads"))?;
    rewrite_site_record(doc, handle, |_| {})?;
    let after = entity_state(doc, handle).ok_or_else(|| invalid("the site's record is not one this crate reads"))?;
    (before == after).then_some(()).ok_or_else(|| invalid("the site's record does not re-encode bit for bit"))
}

/// Qualifies the node of the sites the same way.
fn qualifies_site_node(doc: &mut CadDocument, handle: Handle) -> Result<(), DxfError> {
    let before = node_state(doc, handle).ok_or_else(|| invalid("the node of sites is not one this crate reads"))?;
    rewrite_site_node(doc, handle, |_| {})?;
    let after = node_state(doc, handle).ok_or_else(|| invalid("the node of sites is not one this crate reads"))?;
    (before == after).then_some(()).ok_or_else(|| invalid("the node of sites does not re-encode bit for bit"))
}

/// The site record `site` and its place in the drawing's node of sites.
/// Every site edit is this pair: the record's name slot (its third text,
/// after the class tag and an empty reserved text; the fourth is the
/// description, the fifth a created-by name the record carries) and the
/// node's text for the site's list place. Both records qualify (each
/// re-encodes bit for bit) before either is edited.
fn site_and_node(doc: &mut CadDocument, site: Handle) -> Result<(Handle, usize), DxfError> {
    let node = root_node(doc, KEY_SITES).ok_or_else(|| invalid("the drawing has no node of sites"))?;
    let list = read_site_node(doc, node).ok_or_else(|| invalid("the node of sites cannot be read"))?;
    let at = list.sites.iter().position(|s| s.1 == site.value()).ok_or_else(|| invalid("the site is not in the drawing's node of sites"))?;
    Ok((node, at))
}

/// Renames an existing `site`: the typed edit of the name the record
/// keeps in its name slot and the node of the sites keeps in the site's
/// text. The application's own rename of a site on a staged capture
/// (Civil 3D 2027, one site, no parcels) moved exactly those two texts:
/// the site record (`AECC_PARCEL` over `AeccImpFace`) kept its
/// description and created-by texts, references and graphic data, the
/// node kept its other texts and both records their references, and no
/// other record changed beyond the application's per-save churn of its
/// settings and style objects. On a three-site capture the node text
/// that moved was the renamed site's own list place, its siblings'
/// texts standing.
///
/// The record and the node qualify first — each re-encodes bit for bit —
/// all before anything is edited, so a refusal leaves every record's
/// bits as they were.
///
/// Refused, by name: an empty `name` (the application's rename refuses
/// the empty name — "Name is empty" — while a created site may be
/// unnamed); a drawing without a readable node of sites; a `site` the
/// node does not list; a record that is not a site over `AeccImpFace`
/// or keeps fewer than its four head texts; a `name` another site
/// already carries, any case (the application refuses the duplicate —
/// "The name may exist"); a record or the node that does not re-encode
/// bit for bit.
///
/// Not claimed: the application's save stamps (a word of at most 16
/// body bits beside each record's, and each node entry's, identity,
/// which every save re-seeds — the zero-edit save-as of the captured
/// drawing rewrites exactly them; the writer keeps the records' own),
/// the per-save churn of the application's settings and style objects,
/// and what a rename does to a parcel name shown from a template that
/// names the site (no parcel in the captured drawing carries its name;
/// the corpus's parcel names are style-number names, not site names).
pub fn set_site_name(doc: &mut CadDocument, site: Handle, name: &str) -> Result<(), DxfError> {
    if name.is_empty() {
        return Err(invalid("a site rename needs a name (the application's rename refuses the empty name; only a created site may be unnamed)"));
    }
    let (node, at) = site_and_node(doc, site)?;
    let list = read_site_node(doc, node).ok_or_else(|| invalid("the node of sites cannot be read"))?;
    if list.sites.iter().any(|s| s.1 != site.value() && s.2.eq_ignore_ascii_case(name)) {
        return Err(invalid("a site of that name exists"));
    }
    qualifies_site_record(doc, site)?;
    qualifies_site_node(doc, node)?;
    rewrite_site_record(doc, site, |texts| texts[2] = name.to_string())?;
    rewrite_site_node(doc, node, |texts| texts[at + 1] = name.to_string())?;
    Ok(())
}

/// Sets an existing `site`'s description: the typed edit of the text the
/// site record keeps after its name slot. The application's own edit of
/// a staged capture (Civil 3D 2027) moved that one text: the record kept
/// its name, created-by text, references and graphic data, and the node
/// of the sites — which carries no description — stood unchanged.
///
/// The record qualifies first (it re-encodes bit for bit), so a refusal
/// leaves the drawing's bits as they were. An empty description is the
/// recorded state of the corpus's own sites and is written as any other.
///
/// Refused, by name: a drawing without a readable node of sites; a
/// `site` the node does not list; a record that is not a site over
/// `AeccImpFace` or keeps fewer than its four head texts; a record that
/// does not re-encode bit for bit.
pub fn set_site_description(doc: &mut CadDocument, site: Handle, description: &str) -> Result<(), DxfError> {
    site_and_node(doc, site)?;
    qualifies_site_record(doc, site)?;
    rewrite_site_record(doc, site, |texts| texts[3] = description.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// A drawing with an alignment (for the style tree and alignment
    /// styles) and stand-in nodes: the parcel and feature line style
    /// collections with a default style each, and the node of sites.
    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        crate::classes::aec::civil::add_alignment(&mut doc, "AL0", &[Vector2::new(0.0, -50.0), Vector2::new(100.0, -50.0)], None).unwrap();
        let root = ensure_civil(&mut doc).unwrap();
        let styles = root_node(&doc, KEY_STYLES).unwrap();
        let [parcels, parcel, lines, line, sites] = [(); 5].map(|_| doc.allocate_handle());
        let node = |doc: &mut CadDocument, handle: Handle, owner: Handle, key: i32, children: &[(i32, Handle)]| {
            let refs = children.iter().map(|c| soft_owner(c.1.value())).collect();
            put_object(doc, "AECC_TREE_NODE", handle, owner, Vec::new(), |w| {
                w.write_bit_long(key);
                w.write_bit_long(children.len() as i32);
                for c in children {
                    w.write_bit_long(c.0);
                }
                w.write_bit_long(0);
                bits(w, "010");
            }, Body { refs, strings: vec![String::new()] })
            .unwrap();
        };
        node(&mut doc, parcels, styles, KEY_PARCEL_STYLES, &[(DEFAULT_STYLE_ID, parcel)]);
        node(&mut doc, parcel, parcels, DEFAULT_STYLE_ID, &[]);
        node(&mut doc, lines, styles, KEY_FEATURE_LINE_STYLES, &[(0x8000_0001_u32 as i32, Handle::new(0)), (DEFAULT_STYLE_ID, line)]);
        node(&mut doc, line, lines, DEFAULT_STYLE_ID, &[]);
        add_node_child(&mut doc, styles, KEY_PARCEL_STYLES, parcels, "").unwrap();
        add_node_child(&mut doc, styles, KEY_FEATURE_LINE_STYLES, lines, "").unwrap();
        write_site_node(&mut doc, sites, root, &SiteNode { sites: Vec::new(), own: vec![hard_pointer(0); 3] }).unwrap();
        set_root_entry(&mut doc, KEY_SITES, sites).unwrap();
        doc
    }

    fn arch(doc: &CadDocument, h: Handle) -> crate::classes::ToolsetEntity {
        match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        }
    }

    /// The node of sites of a drawing, with its read site list.
    fn node_of(doc: &CadDocument) -> (Handle, SiteNode) {
        let node = root_node(doc, KEY_SITES).unwrap();
        (node, read_site_node(doc, node).unwrap())
    }

    /// The record's state (bits, references, texts) of a site entity.
    fn record_state(doc: &CadDocument, h: Handle) -> RecordState {
        entity_state(doc, h).unwrap()
    }

    fn round_trip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("civil-site-{tag}-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    /// The typed rename moves the record's name slot and the node's text
    /// for the site's list place, and nothing else: bits, references and
    /// every other text stand on both records.
    #[test]
    fn a_rename_moves_the_name_slot_and_the_node_text() {
        let mut doc = drawing();
        let first = add_site(&mut doc, "Site 1", "first").unwrap();
        let second = add_site(&mut doc, "Second", "").unwrap();
        let (node, list) = node_of(&doc);
        let at = list.sites.iter().position(|s| s.1 == second.value()).unwrap();
        let (record_before, node_before) = (record_state(&doc, second), node_state(&doc, node).unwrap());
        set_site_name(&mut doc, second, "Renamed").unwrap();
        assert_eq!(arch(&doc, second).face_name(), Some(("Renamed".into(), String::new())));
        assert_eq!(arch(&doc, first).face_name(), Some(("Site 1".into(), "first".into())));
        let (record_after, node_after) = (record_state(&doc, second), node_state(&doc, node).unwrap());
        assert_eq!(record_after.bits, record_before.bits);
        assert_eq!(record_after.refs, record_before.refs);
        for (i, (was, now)) in record_before.texts.iter().zip(&record_after.texts).enumerate() {
            if i != 2 {
                assert_eq!(was, now, "record text {i}");
            }
        }
        assert_eq!(record_after.texts[2], "Renamed");
        assert_eq!(node_after.bits, node_before.bits);
        assert_eq!(node_after.refs, node_before.refs);
        for (i, (was, now)) in node_before.texts.iter().zip(&node_after.texts).enumerate() {
            if i != at + 1 {
                assert_eq!(was, now, "node text {i}");
            }
        }
        assert_eq!(node_after.texts[at + 1], "Renamed");
        // The sibling's node text keeps its name.
        assert_eq!(node_after.texts[list.sites.iter().position(|s| s.1 == first.value()).unwrap() + 1], "Site 1");
    }

    /// The named refusals, each leaving every record's bits as they were.
    #[test]
    fn renames_take_the_named_refusals_and_write_nothing() {
        let mut doc = drawing();
        let first = add_site(&mut doc, "Site 1", "").unwrap();
        let second = add_site(&mut doc, "Second", "").unwrap();
        let (node, _) = node_of(&doc);
        let before = (record_state(&doc, first), record_state(&doc, second), node_state(&doc, node).unwrap());
        // The empty name: the application's rename refuses it.
        assert!(set_site_name(&mut doc, first, "").is_err());
        // A duplicate name, any case.
        assert!(set_site_name(&mut doc, second, "SITE 1").is_err());
        // Not a site: an unlisted handle.
        let stranger = doc.allocate_handle();
        assert!(set_site_name(&mut doc, stranger, "Third").is_err());
        // A node the crate cannot read leaves the site record as it was:
        // the drawing's node rewritten with a stray count word refuses
        // the read, and the record is not touched.
        let mut broken = doc.clone();
        let broken_node = root_node(&broken, KEY_SITES).unwrap();
        let owner = object(&broken, broken_node).unwrap().owner;
        put_object(&mut broken, "AECC_PARCEL_NODE", broken_node, owner, Vec::new(), |w| {
            w.write_bit_long(KEY_SITES);
            w.write_bit_long(1);
            w.write_bit_long(0);
            w.write_bit_long(32);
            bits(w, "001");
        }, Body { refs: vec![soft_pointer(0)], strings: vec![String::new()] }).unwrap();
        assert!(set_site_name(&mut broken, first, "Third").is_err());
        assert_eq!(record_state(&broken, first), before.0);
        let after = (record_state(&doc, first), record_state(&doc, second), node_state(&doc, node).unwrap());
        assert_eq!(after, before);
    }

    /// A zero-change rename rewrites both records bit for bit, straight
    /// and through a file roundtrip.
    #[test]
    fn a_zero_change_rename_rewrites_the_records_bit_for_bit() {
        let mut doc = drawing();
        let site = add_site(&mut doc, "Site 1", "first").unwrap();
        let (node, _) = node_of(&doc);
        let before = (record_state(&doc, site), node_state(&doc, node).unwrap());
        set_site_name(&mut doc, site, "Site 1").unwrap();
        assert_eq!((record_state(&doc, site), node_state(&doc, node).unwrap()), before);
        let back = round_trip(&doc, "zero-change");
        assert_eq!((record_state(&back, site), node_state(&back, node).unwrap()), before);
        assert_eq!(arch(&back, site).face_name(), Some(("Site 1".into(), "first".into())));
    }

    /// A rename roundtrips: the file reads back with the new name in the
    /// record and the node, and a further rename stands.
    #[test]
    fn a_rename_roundtrips_and_renames_again() {
        let mut doc = drawing();
        let site = add_site(&mut doc, "Site 1", "").unwrap();
        set_site_name(&mut doc, site, "Renamed").unwrap();
        let mut back = round_trip(&doc, "rename");
        assert_eq!(arch(&back, site).face_name(), Some(("Renamed".into(), String::new())));
        let (_, list) = node_of(&back);
        assert_eq!(list.sites.iter().find(|s| s.1 == site.value()).unwrap().2, "Renamed");
        set_site_name(&mut back, site, "Again").unwrap();
        assert_eq!(arch(&back, site).face_name(), Some(("Again".into(), String::new())));
    }

    /// The description edit moves the record's description slot alone:
    /// the node stands, the empty description is the recorded state and
    /// is written as any other, and the edit roundtrips.
    #[test]
    fn a_description_edit_moves_the_record_text_alone() {
        let mut doc = drawing();
        let site = add_site(&mut doc, "Site 1", "").unwrap();
        let (node, _) = node_of(&doc);
        let node_before = node_state(&doc, node).unwrap();
        set_site_description(&mut doc, site, "described").unwrap();
        assert_eq!(arch(&doc, site).face_name(), Some(("Site 1".into(), "described".into())));
        assert_eq!(node_state(&doc, node).unwrap(), node_before);
        set_site_description(&mut doc, site, "").unwrap();
        assert_eq!(arch(&doc, site).face_name(), Some(("Site 1".into(), String::new())));
        set_site_description(&mut doc, site, "kept").unwrap();
        let back = round_trip(&doc, "description");
        assert_eq!(arch(&back, site).face_name(), Some(("Site 1".into(), "kept".into())));
        // The named refusal: an unlisted handle.
        let stranger = doc.allocate_handle();
        assert!(set_site_description(&mut doc, stranger, "x").is_err());
    }

    /// The captured application stages (env `SITENAME_CAP_DIR`; no
    /// capture byte ships in the tree): every stage's site records and
    /// node of sites decode, and a zero-change update re-encodes them bit
    /// for bit, straight and through a file roundtrip.
    #[test]
    fn sitename_the_captured_records_decode_and_reencode_bit_for_bit() {
        let Some(dir) = std::env::var_os("SITENAME_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let site_records = |doc: &CadDocument| doc.entities().filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL" && a.decode().strings.first().map(String::as_str) == Some("AeccImpFace") => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        }).collect::<Vec<_>>();
        for stage in ["sitename_in", "sitename_s0", "sitename_a", "sitename_b", "align_in", "align_e"] {
            let mut doc = DwgReader::from_file(dir.join(format!("{stage}.dwg"))).unwrap().read().unwrap();
            let sites = site_records(&doc);
            assert!(!sites.is_empty(), "{stage}: no site record");
            let node = root_node(&doc, KEY_SITES).unwrap_or_else(|| panic!("{stage}: no node of sites"));
            let before = (record_state(&doc, sites[0]), node_state(&doc, node).unwrap());
            for site in &sites {
                let name = arch(&doc, *site).face_name().unwrap().0;
                set_site_name(&mut doc, *site, &name).unwrap();
            }
            assert_eq!((record_state(&doc, sites[0]), node_state(&doc, node).unwrap()), before, "{stage}");
            let back = round_trip(&doc, stage);
            assert_eq!((record_state(&back, sites[0]), node_state(&back, node).unwrap()), before, "{stage}");
            assert_eq!(arch(&back, sites[0]).face_name(), arch(&doc, sites[0]).face_name(), "{stage}");
        }
    }

    /// The captured single edits: the writer's edit of the source stage
    /// equals the application's edited records — texts, references and
    /// class body bits — for the rename, the description and the
    /// three-site rename. The application's per-save stamp (a word of at
    /// most 16 body bits per record, one beside each node site entry,
    /// re-seeded every save — the zero-edit save-as rewrites exactly it)
    /// is the only body difference from the application's records, and
    /// the writer keeps the records' own stamps.
    #[test]
    fn sitename_a_one_edit_update_equals_the_application_edited_records() {
        let Some(dir) = std::env::var_os("SITENAME_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        let with_handle = |doc: &CadDocument, handle: u64| doc.entities().find_map(|e| match e {
            EntityType::Extended(x) if x.common.handle.value() == handle => Some(x.common.handle),
            _ => None,
        }).unwrap();
        let node_of = |doc: &CadDocument| root_node(doc, KEY_SITES).unwrap();
        // The differing body bits are the application's save stamps: the
        // same runs two of its own saves differ in (the writer keeps the
        // source record's bits — `ours.bits == source.bits`).
        let stamp_of = |ours: &RecordState, source: &RecordState, edited: &RecordState, entries: usize, what: &str| {
            assert_eq!(ours.bits, source.bits, "{what}: the writer keeps the record's own bits");
            assert_eq!(ours.refs, edited.refs, "{what} refs");
            assert_eq!(ours.texts, edited.texts, "{what} texts");
            let runs = |a: &RecordState, b: &RecordState| {
                let mut runs: Vec<(usize, usize)> = Vec::new();
                for (i, (x, y)) in a.bits.bytes().zip(b.bits.bytes()).enumerate() {
                    if x != y {
                        match runs.last_mut() {
                            Some((_, end)) if *end == i => *end = i + 1,
                            _ => runs.push((i, i + 1)),
                        }
                    }
                }
                runs
            };
            assert_eq!(runs(ours, edited), runs(source, edited), "{what}: the differing runs are the application's save stamps");
            let (first, last) = runs(ours, edited).first().map(|r| r.0).zip(runs(ours, edited).last().map(|r| r.1)).unwrap_or((0, 0));
            // One stamp word (17 bits of span; its zero bits do not
            // differ) per record — the node carries one beside each
            // site entry's 34-bit key.
            assert!(last - first <= 17 + 34 * (entries - 1), "{what}: the stamps span more than the records' words: {first}..{last}");
        };
        // The rename: the application's own edited record of the one-site
        // stage, and its node.
        let (source, edited) = (open("sitename_in"), open("sitename_a"));
        let edited_site = with_handle(&edited, 0xC68);
        let edited_name = arch(&edited, edited_site).face_name().unwrap().0;
        let mut doc = source;
        let site = with_handle(&doc, 0xC68);
        set_site_name(&mut doc, site, &edited_name).unwrap();
        let node_count = read_site_node(&doc, node_of(&doc)).unwrap().sites.len();
        stamp_of(&record_state(&doc, site), &record_state(&open("sitename_in"), with_handle(&open("sitename_in"), 0xC68)), &record_state(&edited, edited_site), 1, "rename record");
        stamp_of(&node_state(&doc, node_of(&doc)).unwrap(), &node_state(&open("sitename_in"), node_of(&open("sitename_in"))).unwrap(), &node_state(&edited, node_of(&edited)).unwrap(), node_count, "rename node");
        // The description edit.
        let (source, edited) = (open("sitename_in"), open("sitename_b"));
        let edited_site = with_handle(&edited, 0xC68);
        let edited_description = arch(&edited, edited_site).face_name().unwrap().1;
        let mut doc = source;
        let site = with_handle(&doc, 0xC68);
        set_site_description(&mut doc, site, &edited_description).unwrap();
        stamp_of(&record_state(&doc, site), &record_state(&open("sitename_in"), with_handle(&open("sitename_in"), 0xC68)), &record_state(&edited, edited_site), 1, "description record");
        // The three-site rename: the renamed site's own node place moves,
        // its siblings' texts stand.
        let (source, edited) = (open("align_in"), open("align_e"));
        let edited_site = with_handle(&edited, 0xC29F);
        let edited_name = arch(&edited, edited_site).face_name().unwrap().0;
        let mut doc = source;
        let site = with_handle(&doc, 0xC29F);
        set_site_name(&mut doc, site, &edited_name).unwrap();
        let node_count = read_site_node(&doc, node_of(&doc)).unwrap().sites.len();
        stamp_of(&record_state(&doc, site), &record_state(&open("align_in"), with_handle(&open("align_in"), 0xC29F)), &record_state(&edited, edited_site), 1, "three-site record");
        let node = node_state(&doc, node_of(&doc)).unwrap();
        stamp_of(&node, &node_state(&open("align_in"), node_of(&open("align_in"))).unwrap(), &node_state(&edited, node_of(&edited)).unwrap(), node_count, "three-site node");
        assert_eq!(node.texts, node_state(&edited, node_of(&edited)).unwrap().texts, "three-site node texts");
    }

    fn feature_line_with_edge_marker(marker: i32, keyed: bool) -> (CadDocument, Handle, i32) {
        let mut doc = drawing();
        let site = add_site(&mut doc, "Edge marker site", "").unwrap();
        let vertices = [
            FeatureLineVertex { point: Vector3::new(0.0, 0.0, 10.0), bulge: 0.0, elevation_point: false },
            FeatureLineVertex { point: Vector3::new(20.0, 0.0, 12.0), bulge: 0.0, elevation_point: false },
        ];
        let line = add_feature_line_vertices(&mut doc, site, "Marker fixture", &vertices, None).unwrap();
        let record = arch(&doc, line);
        let edge = record.feature_line_edge().unwrap();
        let container = record.feature_line_container().unwrap();
        let EntityType::Extended(entity) = doc.get_entity(line).unwrap() else {
            panic!("the feature line is an extended entity");
        };
        let common = entity.common.clone();
        let refs = vec![soft_pointer(0), hard_pointer(container), hard_pointer(container), soft_pointer(0), hard_pointer(0)];
        let strings = ["AeccImpFeatureLine", "", "", "Marker fixture"].map(str::to_owned).to_vec();
        put_entity(
            &mut doc,
            "AECC_FEATURE_LINE",
            common,
            |writer| {
                for value in [80, 0, 80, 80, 0, 0x1002_5F04] {
                    writer.write_bit_long(value);
                }
                if keyed {
                    bits(writer, "010101");
                    bits(writer, "00000001");
                    writer.write_bit_long(0x0D00_0001);
                    writer.write_bit_long(42);
                    writer.write_bit_long(0);
                    bits(writer, &"0".repeat(121));
                } else {
                    bits(writer, "010010");
                    bits(writer, &"0".repeat(128));
                }
                writer.write_bit_long(marker);
                writer.write_bit_long(edge);
                bits(writer, "1101000");
                writer.write_bit_short(VERSION);
            },
            Body { refs, strings },
        )
        .unwrap();
        (doc, line, edge)
    }

    #[test]
    fn feature_line_edge_marker_one_names_the_site_edge() {
        let (doc, line, edge) = feature_line_with_edge_marker(1, false);
        assert_eq!(arch(&doc, line).feature_line_edge(), Some(edge));
        let vertices = feature_line_vertices(&doc, line).unwrap();
        assert_eq!(vertices.len(), 2);
        assert_eq!(vertices[0].point, Vector3::new(0.0, 0.0, 10.0));
        assert_eq!(vertices[1].point, Vector3::new(20.0, 0.0, 12.0));
    }

    #[test]
    fn feature_line_edge_markers_zero_and_unknown_keep_their_behavior() {
        let (doc, line, edge) = feature_line_with_edge_marker(0, false);
        assert_eq!(arch(&doc, line).feature_line_edge(), Some(edge));
        let (doc, line, _) = feature_line_with_edge_marker(2, false);
        assert_eq!(arch(&doc, line).feature_line_edge(), None);
    }

    #[test]
    fn feature_line_keyed_head_resolves_the_site_edge() {
        for marker in [0, 1] {
            let (doc, line, edge) = feature_line_with_edge_marker(marker, true);
            let record = arch(&doc, line);
            assert_eq!(record.feature_line_edge(), Some(edge));
            let vertices = feature_line_vertices(&doc, line).unwrap();
            assert_eq!(vertices.len(), 2);
            assert_eq!(vertices[0].point, Vector3::new(0.0, 0.0, 10.0));
            assert_eq!(vertices[1].point, Vector3::new(20.0, 0.0, 12.0));
        }
    }

    #[test]
    fn feature_line_keyed_head_rejects_unknown_edge_marker() {
        let (doc, line, _) = feature_line_with_edge_marker(2, true);
        assert_eq!(arch(&doc, line).feature_line_edge(), None);
    }

    #[test]
    fn sites_and_their_alignments_round_trip() {
        let v = Vector2::new;
        let mut doc = drawing();
        let s1 = add_site(&mut doc, "Site 1", "first").unwrap();
        let s2 = add_site(&mut doc, "Second", "").unwrap();
        add_site(&mut doc, "site 1", "").unwrap_err();
        let a1 = add_alignment_on_site(&mut doc, s1, "AL1", &[v(0.0, 0.0), v(100.0, 0.0), v(200.0, 50.0)], &[VertexCurve::Arc(80.0)], None).unwrap();
        let a2 = add_alignment_on_site(&mut doc, s1, "AL2", &[v(0.0, 50.0), v(100.0, 80.0)], &[], None).unwrap();
        // Crossing AL1's arc is accepted (in a copy, so the drawing below
        // keeps two alignments).
        add_alignment_on_site(&mut doc.clone(), s1, "AL3", &[v(100.0, -20.0), v(100.0, 40.0)], &[], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-site-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(arch(&back, s1).face_name(), Some(("Site 1".into(), "first".into())));
        assert_eq!(arch(&back, s2).face_name(), Some(("Second".into(), String::new())));
        let container = arch(&back, s1).typed_handles()[5].0;
        let c = object(&back, Handle::new(container)).unwrap();
        assert_eq!(c.site_members(), vec![a1.value(), a2.value()]);
        let edges = c.topology().unwrap().edges;
        assert_eq!(edges.len(), 2);
        assert!(edges[0].iter().any(|p| p.bulge > 0.0));
        assert_eq!(edges[1].iter().map(|p| p.point).collect::<Vec<_>>(), vec![v(0.0, 50.0), v(100.0, 80.0)]);
        assert_eq!(arch(&back, a1).alignment_container(), Some(container));
        assert_eq!(arch(&back, a2).alignment_name(), Some("AL2".into()));
        let node = read_site_node(&back, root_node(&back, KEY_SITES).unwrap()).unwrap();
        assert_eq!(node.sites.iter().map(|s| (s.1, s.2.as_str())).collect::<Vec<_>>(), vec![(s1.value(), "Site 1"), (s2.value(), "Second")]);
        // The second site is empty; an alignment joins it after a write.
        let mut doc = back;
        add_alignment_on_site(&mut doc, s2, "AL4", &[v(0.0, 200.0), v(100.0, 200.0)], &[], None).unwrap();
        add_alignment_on_site(&mut doc, a1, "AL5", &[v(0.0, 300.0), v(100.0, 300.0)], &[], None).unwrap_err();
    }

    #[test]
    fn members_without_points_keep_their_empty_edges() {
        let p = Vector3::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let a = add_alignment_on_site(&mut doc, s, "AL1", &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)], &[], None).unwrap();
        // The container as the application leaves it when the alignment
        // has no points (WT04): an empty edge with flags 0x10, the outside
        // face with flags 6 and no entries.
        let (container, mut members, parcels, style, _) = members_of(&mut doc, s).unwrap();
        members[0].path.clear();
        members[0].read = Some(ReadEdge { flags: 0x10, plain: Vec::new(), inserted_z: Vec::new(), points: Vec::new(), inserted: Vec::new(), shape: Vec::new() });
        write_container(&mut doc, container, s, &members, &parcels, style, NextIds { node: 5, outside: 6, ..NextIds::default() }).unwrap();
        let t = object(&doc, container).unwrap().topology().unwrap();
        assert_eq!((t.edges.len(), t.edges[0].len(), t.edge_flags[0], t.next_node, t.outside_face_flags), (1, 0, 0x10, 5, 6));
        // A feature line joins it: the empty edge is kept, the line's
        // nodes take the next free ids and it makes the outside face.
        add_feature_line(&mut doc, s, "FL2", &[p(0.0, 50.0, 5.0), p(100.0, 50.0, 6.0)], None).unwrap();
        let c = object(&doc, container).unwrap();
        let t = c.topology().unwrap();
        assert_eq!(t.edges.iter().map(|e| e.len()).collect::<Vec<_>>(), vec![0, 2]);
        assert_eq!(t.edges[1].iter().map(|v| v.node).collect::<Vec<_>>(), vec![5, 6]);
        assert_eq!((t.edge_flags[0], t.outside_face_flags), (0x10, 14));
        assert_eq!(c.site_members()[0], a.value());
    }

    #[test]
    fn an_unnamed_site_stands_and_keeps_its_description() {
        // Survey-4D: the application holds a site named "" described
        // "Administrator" (the parcels' and lot lines' site).
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let s = add_site(&mut doc, "", "Administrator").unwrap();
        add_site(&mut doc, "", "another").unwrap_err();
        let path = std::env::temp_dir().join(format!("civil-site-unnamed-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(arch(&back, s).face_name().unwrap(), (String::new(), "Administrator".to_string()));
    }

    #[test]
    fn a_new_drawing_gets_the_node_of_sites() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let a = add_alignment_on_site(&mut doc, s, "AL1", &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)], &[], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-site-new-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let node = read_site_node(&back, root_node(&back, KEY_SITES).unwrap()).unwrap();
        assert_eq!(node.sites.len(), 1);
        // A new drawing gets the default parcel and feature line styles.
        let parcel = default_style_of(&back, KEY_PARCEL_STYLES).unwrap();
        assert_eq!(object(&back, Handle::new(parcel)).unwrap().dxf_name, "AECC_PARCEL_STYLE");
        assert_eq!(arch(&back, s).typed_handles()[6].0, parcel);
        let line = default_style_of(&back, KEY_FEATURE_LINE_STYLES).unwrap();
        assert_eq!(object(&back, Handle::new(line)).unwrap().dxf_name, "AECC_FEATURELINE_STYLE");
        assert_eq!(arch(&back, a).alignment_container(), Some(arch(&back, s).typed_handles()[5].0));
    }

    #[test]
    fn feature_lines_join_their_site() {
        let v = Vector2::new;
        let p = Vector3::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let f1 = add_feature_line(&mut doc, s, "FL1", &[p(0.0, 0.0, 10.0), p(50.0, 0.0, 12.0), p(100.0, 30.0, 11.0)], None).unwrap();
        let a = add_alignment_on_site(&mut doc, s, "AL1", &[v(0.0, 100.0), v(100.0, 100.0), v(150.0, 120.0)], &[VertexCurve::None], None).unwrap();
        let f2 = add_feature_line(&mut doc, s, "FL2", &[p(0.0, 50.0, 5.0), p(100.0, 50.0, 6.0)], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-feature-line-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let container = arch(&back, s).typed_handles()[5].0;
        let c = object(&back, Handle::new(container)).unwrap();
        assert_eq!(c.site_members(), vec![f1.value(), a.value(), f2.value()]);
        let edges = c.topology().unwrap().edges;
        assert_eq!(edges[0].iter().map(|v| v.z).collect::<Vec<_>>(), vec![10.0, 12.0, 11.0]);
        assert_eq!(edges[2].iter().map(|v| (v.point, v.z)).collect::<Vec<_>>(), vec![(v(0.0, 50.0), 5.0), (v(100.0, 50.0), 6.0)]);
        assert_eq!(arch(&back, f2).decode().strings.last().map(String::as_str), Some("FL2"));
        // The alignment keeps its member number (2) as its edge id.
        let (w, _) = super::super::alignment::rewritable(&back, a, |_| None).unwrap();
        assert_eq!(w.edge, 2);
    }

    #[test]
    fn a_feature_line_along_another_shares_its_stretch() {
        let v = Vector2::new;
        let p = Vector3::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let f2 = add_feature_line(&mut doc, s, "FL2", &[p(0.0, 50.0, 5.0), p(100.0, 50.0, 6.0)], None).unwrap();
        let f3 = add_feature_line(&mut doc, s, "FL3", &[p(20.0, 50.0, 0.0), p(80.0, 50.0, 0.0)], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-feature-line-along-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let c = object(&back, Handle::new(arch(&back, s).typed_handles()[5].0)).unwrap();
        assert_eq!(c.site_members(), vec![f2.value(), f3.value()]);
        // The shared stretch (20,50)-(80,50) starts with 0x2000 in the
        // earlier member and with 0x1000, without the follow marks, in the
        // later one.
        let edges = c.topology().unwrap().edges;
        let start = |mark: i32| edges.iter().flatten().find(|x| x.flags & mark != 0).map(|x| (x.point, x.flags & 0x30));
        assert_eq!(start(0x2000).map(|x| x.0), Some(v(20.0, 50.0)));
        assert_eq!(start(0x1000), Some((v(20.0, 50.0), 0)));
    }

    #[test]
    fn a_crossing_feature_line_splits_at_its_own_elevation() {
        let p = Vector3::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        add_feature_line(&mut doc, s, "FL1", &[p(0.0, 0.0, 10.0), p(50.0, 0.0, 12.0), p(100.0, 30.0, 11.0)], None).unwrap();
        add_feature_line(&mut doc, s, "FLZ", &[p(25.0, -20.0, 8.0), p(25.0, 20.0, 9.0)], None).unwrap();
        // A third line closing a region with them adds a grading of the
        // face, listed with it in the container.
        let before = doc.entities().count();
        add_feature_line(&mut doc, s, "FLW", &[p(10.0, 10.0, 5.0), p(90.0, 10.0, 7.0)], None).unwrap();
        let grading = doc.entities().filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING" => Some(x.common.handle.value()),
                _ => None,
            },
            _ => None,
        });
        let grading: Vec<u64> = grading.collect();
        assert_eq!((doc.entities().count() - before, grading.len()), (2, 1));
        let container = arch(&doc, s).typed_handles()[5].0;
        assert!(object(&doc, Handle::new(container)).unwrap().typed_handles().contains(&(grading[0], 4)));
        let edges = object(&doc, Handle::new(container)).unwrap().topology().unwrap().edges;
        let at = |e: &Vec<crate::classes::aec::civil::TopologyVertex>| e.iter().map(|v| (v.point.x, v.z, v.flags)).collect::<Vec<_>>();
        assert_eq!(at(&edges[0])[1], (25.0, 8.5, 0x430));
        // The new line's points are marked as the earlier lines' are; the
        // third line crosses it at its own elevation there.
        assert_eq!(at(&edges[1]), vec![(25.0, 8.0, 0xB2), (25.0, 8.5, 0x430), (25.0, 5.375, 0x430), (25.0, 9.0, 0xA)]);
    }

    /// acadrust#1012: a line crossing an arc twice on an empty site. The
    /// container is the one Civil 3D 2027 saved for it
    /// (`parcel-free-double-crossing.dwg`): crossings 5 and 6, the arc and
    /// the line both run from 5 to 6 with the lens (face 2) between them,
    /// and the lens gets a grading at (5, -2, 1) listed in its slot.
    #[test]
    fn a_line_crossing_an_arc_twice_closes_a_graded_lens() {
        let v = |x: f64, y: f64, bulge: f64| FeatureLineVertex { point: Vector3::new(x, y, 1.0), bulge, elevation_point: false };
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        add_feature_line_vertices(&mut doc, s, "A", &[v(0.0, 0.0, 0.5), v(10.0, 0.0, 0.0)], None).unwrap();
        add_feature_line_vertices(&mut doc, s, "B", &[v(-2.0, -1.5, 0.0), v(12.0, -1.5, 0.0)], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-fl-lens-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let container = object(&back, Handle::new(arch(&back, s).typed_handles()[5].0)).unwrap();
        let t = container.topology().unwrap();
        assert_eq!((t.next_node, t.edge_ids.clone(), t.face_ids.clone(), t.outside_entries.clone()), (7, vec![1, 2], vec![1, 2], vec![(1, 0)]));
        let run = |e: &Vec<crate::classes::aec::civil::TopologyVertex>| e.iter().map(|v| (v.node, v.flags, v.faces)).collect::<Vec<_>>();
        assert_eq!(run(&t.edges[0]), vec![(1, 0x10F0032, (1, 1)), (5, 0x10F0430, (2, 1)), (6, 0x10F0430, (1, 1)), (2, 0xA, (0, 0))]);
        assert_eq!(run(&t.edges[1]), vec![(3, 0xB2, (1, 1)), (5, 0x430, (1, 2)), (6, 0x430, (1, 1)), (4, 0xA, (0, 0))]);
        let lens = t.edges[0][1].bulge;
        assert!((lens - 0.29488391230952893).abs() < 1e-9, "{lens}");
        let grading = back.entities().find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING" => Some(x.common.handle.value()),
                _ => None,
            },
            _ => None,
        });
        let grading = grading.expect("the lens has a grading");
        assert_eq!(container.typed_handles()[6..8], [(0, 4), (grading, 4)]);
    }

    #[test]
    fn feature_lines_keep_their_arcs_and_elevation_points() {
        let v = |x: f64, y: f64, z: f64, bulge: f64, elevation_point: bool| FeatureLineVertex { point: Vector3::new(x, y, z), bulge, elevation_point };
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let bad = [v(0.0, 0.0, 10.0, 0.0, true), v(50.0, 0.0, 10.0, 0.0, false)];
        add_feature_line_vertices(&mut doc, s, "X", &bad, None).unwrap_err();
        let a = [v(0.0, 0.0, 10.0, 0.0, false), v(25.0, 0.0, 11.0, 0.0, true), v(50.0, 0.0, 10.0, 0.5, false), v(100.0, 0.0, 14.0, -0.3, false), v(150.0, 20.0, 12.0, 0.0, false)];
        let fa = add_feature_line_vertices(&mut doc, s, "FLA", &a, None).unwrap();
        let b = [v(0.0, 50.0, 5.0, 0.0, false), v(30.0, 50.0, 6.0, 0.0, true), v(60.0, 50.0, 7.0, 0.0, true), v(100.0, 50.0, 6.0, 0.0, false)];
        let fb = add_feature_line_vertices(&mut doc, s, "FLB", &b, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-fl-arcs-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let (_, members, _, _, _) = members_of(&mut back, s).unwrap();
        for (h, want) in [(fa, &a[..]), (fb, &b[..])] {
            let m = members.iter().find(|m| m.handle == h.value()).unwrap();
            assert_eq!(m.path.iter().map(|p| p.1.unwrap_or(0.0)).collect::<Vec<_>>(), want.iter().map(|v| v.bulge).collect::<Vec<_>>());
            assert_eq!(m.elevations, want.iter().map(|v| v.point.z).collect::<Vec<_>>());
            assert_eq!(m.elevation_points, want.iter().map(|v| v.elevation_point).collect::<Vec<_>>());
        }
    }


    #[test]
    fn feature_lines_across_lot_lines_number_the_crossings_again() {
        let p = Vector3::new;
        let w = Vector2::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let (_, made) = add_lot_line(&mut doc, s, &[(w(0.0, 0.0), 0.0), (w(100.0, 0.0), 0.0), (w(100.0, 50.0), 0.0), (w(0.0, 50.0), 0.0)], true, None).unwrap();
        add_feature_line(&mut doc, s, "FL1", &[p(-20.0, 25.0, 5.0), p(120.0, 25.0, 6.0)], None).unwrap();
        let (container, ..) = members_of(&mut doc, s).unwrap();
        let t = object(&doc, container).unwrap().topology().unwrap();
        // The crossings take 7 and 8 first, then 9 and 10 in the lot
        // line's order.
        let ids: Vec<(f64, i32)> = t.edges.iter().flatten().filter(|v| v.point.y == 25.0 && (v.point.x == 0.0 || v.point.x == 100.0)).map(|v| (v.point.x, v.node)).collect();
        assert!(ids.contains(&(100.0, 9)) && ids.contains(&(0.0, 10)), "{ids:?}");
        assert_eq!(t.next_node, 11);
        // The split takes face 3, then the parts are numbered again: 4 and
        // 5; the parcel lies over both, and the container reads back.
        let mut faces = t.face_ids.clone();
        faces.sort_unstable();
        assert_eq!(faces, vec![1, 4, 5]);
        assert_eq!(arch(&doc, made[0]).parcel_faces(), Some((1, vec![4, 5])));
        add_lot_line(&mut doc, s, &[(w(50.0, -20.0), 0.0), (w(50.0, 70.0), 0.0)], false, None).unwrap();
    }

    fn count_arch(doc: &CadDocument, dxf: &str) -> usize {
        doc.entities().filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == dxf))).count()
    }

    #[test]
    fn a_parcel_records_its_boundary_and_a_silent_one_does_not() {
        let v = Vector2::new;
        let ring = [v(0.0, 0.0), v(100.0, 0.0), v(100.0, 50.0), v(0.0, 50.0)];
        // add_parcel: the created-from-object form — the boundary carries
        // exactly one parcel-segment record (Align-2's oracle: 1 parcel,
        // 1 segment whose corners are the ring).
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site", "").unwrap();
        // add_site itself writes the site's own parcel record; count from it.
        let base = count_arch(&doc, "AECC_PARCEL");
        add_parcel(&mut doc, s, &ring, None).unwrap();
        assert_eq!(count_arch(&doc, "AECC_PARCEL_SEGMENT"), 1);
        assert_eq!(count_arch(&doc, "AECC_PARCEL"), base + 1);
        // add_parcel_without_segment: the composed build's form — the
        // closed lot line still joins the container and makes the face,
        // and its slot adopts a record the caller names. With nothing to
        // adopt it refuses: the member handle may not sit in the
        // container's edge slot with no record behind it (no dangling
        // reference), and a handle that is not a parcel segment of this
        // site is no structural link to adopt.
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site", "").unwrap();
        let not_a_segment = add_parcel(&mut doc, s, &ring, None).unwrap();
        add_parcel_without_segment(&mut doc, s, not_a_segment, &ring, None).unwrap_err();
        let never_allocated = Handle::new(0xFFFF);
        add_parcel_without_segment(&mut doc, s, never_allocated, &ring, None).unwrap_err();
        // A parcel segment of another site is not this site's lot line.
        let s2 = add_site(&mut doc, "Site 2", "").unwrap();
        let other_site = add_parcel_segment_record(&mut doc, s2, 1, None, None).unwrap();
        add_parcel_without_segment(&mut doc, s, other_site, &ring, None).unwrap_err();
        // The site's own record (add_parcel's boundary) and Site 2's: the
        // refused joins wrote nothing.
        assert_eq!(count_arch(&doc, "AECC_PARCEL_SEGMENT"), 2);
    }

    #[test]
    fn the_segment_record_and_the_silent_parcel_compose_to_the_oracle_census() {
        // The composed build (E-1) over Align-2's oracle shape: the
        // parcel-segment set is written first and carries the boundary
        // record (corners == the parcel ring, exactly as decoded); the
        // parcel adds none and its edge slot adopts the record.
        let v = Vector2::new;
        let ring = [v(3820.2309548999183, 2914.98799626017), v(5850.325349580031, 2914.98799626017), v(5850.325349580031, 4999.86946262978), v(3820.2309548999183, 4999.86946262978)];
        let geometry = crate::classes::aec::civil::ParcelSegmentGeometry {
            label_point: v(3820.330954899918, 2915.08799626017),
            corners: ring,
        };
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site", "").unwrap();
        let base = count_arch(&doc, "AECC_PARCEL");
        let record = add_parcel_segment_record(&mut doc, s, 1, Some(&geometry), None).unwrap();
        let parcel = add_parcel_without_segment(&mut doc, s, record, &ring, None).unwrap();
        assert_eq!(count_arch(&doc, "AECC_PARCEL_SEGMENT"), 1);
        assert_eq!(count_arch(&doc, "AECC_PARCEL"), base + 1);
        // The container's one edge slot points at the adopted record, and
        // the site reads back (the member kind comes from the record).
        let (_, members, parcels, _, _) = members_of(&mut doc, s).unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(parcels, vec![parcel.value()]);
        // It survives the file: one record, whose geometry reads back
        // bit-exact, and the adopted slot with it.
        let path = std::env::temp_dir().join(format!("civil-parcel-segment-e1-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(count_arch(&back, "AECC_PARCEL_SEGMENT"), count_arch(&doc, "AECC_PARCEL_SEGMENT"));
        assert_eq!(count_arch(&back, "AECC_PARCEL"), count_arch(&doc, "AECC_PARCEL"));
        let (back_record_handle, back_record) = back.entities().find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL_SEGMENT" => Some((x.common.handle, a.clone())),
                _ => None,
            },
            _ => None,
        }).unwrap();
        assert_eq!(back_record.parcel_segment_geometry(), Some(geometry));
        assert_eq!(back_record_handle, record);
        let (_, members, parcels, _, _) = members_of(&mut back, s).unwrap();
        assert_eq!((members.len(), parcels), (1, vec![parcel.value()]));
    }

    #[test]
    fn a_record_written_for_another_slot_is_refused() {
        // The adopted record keeps the edge id it was written with; the
        // container gives the parcel's slot its member position. A record
        // whose edge id disagrees with the slot it would be adopted into
        // is refused before anything is written (the composed test is the
        // agreeing case: edge 1, first member).
        let v = Vector2::new;
        let ring = [v(0.0, 0.0), v(100.0, 0.0), v(100.0, 50.0), v(0.0, 50.0)];
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site", "").unwrap();
        let record = add_parcel_segment_record(&mut doc, s, 2, None, None).unwrap();
        add_parcel_without_segment(&mut doc, s, record, &ring, None).unwrap_err();
        // Nothing was written for the refused join: the parcel count is
        // the site's own only, and the container still reads back.
        let base = count_arch(&doc, "AECC_PARCEL");
        assert_eq!(count_arch(&doc, "AECC_PARCEL_SEGMENT"), 1);
        let (_, members, _, _, _) = members_of(&mut doc, s).unwrap();
        assert!(members.is_empty());
        // A record written for the slot it takes (edge 1, first member)
        // composes.
        let record = add_parcel_segment_record(&mut doc, s, 1, None, None).unwrap();
        let parcel = add_parcel_without_segment(&mut doc, s, record, &ring, None).unwrap();
        assert_eq!(count_arch(&doc, "AECC_PARCEL"), base + 1);
        let (_, members, parcels, _, _) = members_of(&mut doc, s).unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(parcels, vec![parcel.value()]);
    }

    #[test]
    fn drawn_rings_carry_their_faces_without_splitting() {
        // The E-2 form: two drawn rings overlapping as drawn — the second
        // crosses the first — one parcel each, each boundary the record
        // the caller names (E-1's adoption, by handle: no recordless
        // slot). No cell-splitting: the container carries outside + one
        // face per ring.
        let v = Vector2::new;
        let ring1 = [v(0.0, 0.0), v(100.0, 0.0), v(100.0, 50.0), v(0.0, 50.0)];
        let ring2 = [v(50.0, 10.0), v(150.0, 10.0), v(150.0, 60.0), v(50.0, 60.0)];
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let base = count_arch(&doc, "AECC_PARCEL");
        let geometry1 = crate::classes::aec::civil::ParcelSegmentGeometry { label_point: v(5.0, 5.0), corners: ring1 };
        let geometry2 = crate::classes::aec::civil::ParcelSegmentGeometry { label_point: v(55.0, 15.0), corners: ring2 };
        let record1 = add_parcel_segment_record(&mut doc, s, 1, Some(&geometry1), None).unwrap();
        let record2 = add_parcel_segment_record(&mut doc, s, 2, Some(&geometry2), None).unwrap();
        let made = add_parcel_drawn_rings(&mut doc, s, &[
            DrawnRing { corners: ring1.to_vec(), label: v(50.0, 25.0) },
            DrawnRing { corners: ring2.to_vec(), label: v(100.0, 35.0) },
        ], &[record1, record2], None).unwrap();
        assert_eq!(made.len(), 2);
        assert_eq!(count_arch(&doc, "AECC_PARCEL"), base + 2);
        // Record reuse: no second segment record; the container's first
        // edge slots point at the adopted records.
        assert_eq!(count_arch(&doc, "AECC_PARCEL_SEGMENT"), 2);
        let container = Handle::new(arch(&doc, s).typed_handles().get(5).map(|r| r.0).unwrap());
        let o = object(&doc, container).unwrap();
        let refs = o.typed_handles();
        assert_eq!(refs.first().map(|r| r.0), Some(record1.value()));
        assert!(refs.iter().any(|r| r.0 == record2.value()));
        let t = o.topology().unwrap();
        assert_eq!(t.edges.len(), 2);
        assert_eq!(t.face_ids, vec![1, 2, 3]);
        // The face→parcel references point at the PARCEL records — the
        // handles the parcels were written under, allocated before the
        // container (no pointer at a handle allocated later).
        let parcel_handles: Vec<_> = made.iter().map(|p| p.value()).collect();
        for h in &parcel_handles {
            assert!(refs.iter().any(|r| r.0 == *h), "container lists the parcel handle {h:#x}");
        }
        // The parcels' records carry the drawn rings and their labels.
        let parcels: Vec<_> = doc.entities().filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL" && a.parcel_site().is_some() => Some(a.clone()),
                _ => None,
            },
            _ => None,
        }).collect();
        assert_eq!(parcels.len(), 2);
        let mut labels: Vec<_> = parcels.iter().map(|a| a.parcel_label().unwrap()).collect();
        labels.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert_eq!(labels, vec![v(50.0, 25.0), v(100.0, 35.0)]);
        // It survives the file: the records and the topology with them.
        let path = std::env::temp_dir().join(format!("civil-parcel-drawn-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(count_arch(&back, "AECC_PARCEL"), count_arch(&doc, "AECC_PARCEL"));
        assert_eq!(count_arch(&back, "AECC_PARCEL_SEGMENT"), 2);
        let ob = object(&back, container).unwrap();
        assert_eq!(ob.topology().unwrap().edges.len(), 2);
    }

    #[test]
    fn drawn_rings_refuse_the_shapes_the_form_does_not_carry() {
        let v = Vector2::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let ring = [v(0.0, 0.0), v(100.0, 0.0), v(100.0, 50.0), v(0.0, 50.0)];
        let record = add_parcel_segment_record(&mut doc, s, 1, None, None).unwrap();
        let one = &[DrawnRing { corners: ring.to_vec(), label: v(50.0, 25.0) }];
        // Not a ring.
        add_parcel_drawn_rings(&mut doc, s, &[DrawnRing { corners: vec![v(0.0, 0.0), v(100.0, 0.0)], label: v(50.0, 0.0) }], &[record], None).unwrap_err();
        // A ring that crosses itself.
        add_parcel_drawn_rings(&mut doc, s, &[DrawnRing { corners: vec![v(0.0, 0.0), v(100.0, 100.0), v(100.0, 0.0), v(0.0, 100.0)], label: v(50.0, 50.0) }], &[record], None).unwrap_err();
        // A ring without its record: the slot may not point at a handle
        // with no record behind it (no dangling reference).
        add_parcel_drawn_rings(&mut doc, s, one, &[], None).unwrap_err();
        // A handle that is not a parcel segment of this site.
        let s2 = add_site(&mut doc, "Site 2", "").unwrap();
        let other = add_parcel_segment_record(&mut doc, s2, 1, None, None).unwrap();
        add_parcel_drawn_rings(&mut doc, s, one, &[other], None).unwrap_err();
        // A record written for another slot (edge 2 for the first ring).
        let wrong = add_parcel_segment_record(&mut doc, s, 2, None, None).unwrap();
        add_parcel_drawn_rings(&mut doc, s, one, &[wrong], None).unwrap_err();
        // The site already carries a member: the drawn set is the site's
        // own topology form, placed on an empty container.
        add_lot_line(&mut doc, s, &[(v(-20.0, -20.0), 0.0), (v(-10.0, -10.0), 0.0)], false, None).unwrap();
        add_parcel_drawn_rings(&mut doc, s, one, &[record], None).unwrap_err();
    }

    #[test]
    fn edited_feature_lines_keep_their_node_ids_and_keys() {
        let v = |x: f64, z: f64, elevation_point: bool| FeatureLineVertex { point: Vector3::new(x, 0.0, z), bulge: 0.0, elevation_point };
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let fl = add_feature_line_vertices(&mut doc, s, "FLB", &[v(0.0, 10.0, false), v(100.0, 10.0, false)], None).unwrap();
        set_feature_line_vertices(&mut doc, fl, &[v(0.0, 10.0, false), v(25.0, 11.0, true), v(100.0, 10.0, false)]).unwrap();
        set_feature_line_vertices(&mut doc, fl, &[v(0.0, 10.0, false), v(25.0, 11.0, true), v(60.0, 12.0, true), v(100.0, 10.0, false)]).unwrap();
        // Removing the first elevation point frees neither its id nor its key.
        set_feature_line_vertices(&mut doc, fl, &[v(0.0, 10.0, false), v(60.0, 12.0, true), v(100.0, 9.0, false)]).unwrap();
        let path = std::env::temp_dir().join(format!("civil-fl-edit-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let (container, members, _, _, _) = members_of(&mut back, s).unwrap();
        let t = object(&back, container).unwrap().topology().unwrap();
        assert_eq!(t.edges[0].iter().map(|v| (v.point.x, v.z, v.node, v.key)).collect::<Vec<_>>(), vec![(0.0, 10.0, 1, 0), (60.0, 12.0, 4, 2), (100.0, 9.0, 2, 0)]);
        assert_eq!((t.next_node, t.next_key, t.outside_face_flags), (5, 3, 6));
        assert_eq!(members[0].elevation_points, vec![false, true, false]);
        assert!(set_feature_line_vertices(&mut back, fl, &[v(0.0, 10.0, true), v(100.0, 10.0, false)]).is_err());
        // The newest member keeps the point marks and edge flag 0x800 a
        // container read gave it.
        let (container, mut members, parcels, style, next) = members_of(&mut back, s).unwrap();
        let read = members[0].read.as_mut().unwrap();
        read.flags |= 0x800;
        read.points[1] |= 0x20;
        write_container(&mut back, container, s, &members, &parcels, style, next).unwrap();
        let t = object(&back, container).unwrap().topology().unwrap();
        assert_eq!((t.edge_flags[0] & 0x800, t.edges[0][1].flags & 0x30, t.edges[0][2].flags & 8), (0x800, 0x20, 8));
    }

    #[test]
    fn parcels_take_their_faces() {
        let v = Vector2::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let a = add_alignment_on_site(&mut doc, s, "AL1", &[v(0.0, -20.0), v(100.0, -20.0)], &[], None).unwrap();
        let p1 = add_parcel(&mut doc, s, &[v(0.0, 0.0), v(100.0, 0.0), v(100.0, 50.0), v(0.0, 50.0)], None).unwrap();
        // Clockwise, its extents' middle on the boundary.
        let p2 = add_parcel(&mut doc, s, &[v(200.0, 0.0), v(200.0, 50.0), v(300.0, 50.0)], None).unwrap();
        add_parcel(&mut doc, s, &[v(50.0, -40.0), v(60.0, -40.0), v(55.0, 10.0)], None).unwrap_err();
        add_parcel(&mut doc, s, &[v(0.0, 100.0), v(10.0, 110.0), v(10.0, 100.0), v(0.0, 110.0)], None).unwrap_err();
        add_parcel(&mut doc, s, &[v(0.0, 100.0), v(10.0, 100.0)], None).unwrap_err();
        let path = std::env::temp_dir().join(format!("civil-parcels-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let container = arch(&back, s).typed_handles()[5].0;
        let topology = object(&back, Handle::new(container)).unwrap().topology().unwrap();
        let area = |run: &Vec<Vector2>| run.windows(2).map(|w| w[0].cross(&w[1])).sum::<f64>() / 2.0;
        for (p, number, want) in [(p1, 1, 5000.0), (p2, 2, 2500.0)] {
            let parcel = arch(&back, p);
            assert_eq!(parcel.parcel_site(), Some(s.value()));
            let (n, face) = parcel.parcel_face().unwrap();
            assert_eq!(n, number);
            let loops = topology.face_polylines(face);
            assert_eq!(loops.len(), 1);
            assert!((area(&loops[0]) - want).abs() < 1e-9);
        }
        // The site still takes members after its parcels.
        let f = add_feature_line(&mut back, s, "FL1", &[Vector3::new(0.0, 80.0, 5.0), Vector3::new(100.0, 80.0, 6.0)], None).unwrap();
        let refs: Vec<u64> = object(&back, Handle::new(container)).unwrap().typed_handles().iter().map(|r| r.0).collect();
        let lines: Vec<u64> = refs.iter().step_by(2).take(4).copied().collect();
        assert_eq!((lines[0], lines[3]), (a.value(), f.value()));
        assert_eq!(&refs[10..14], &[p1.value(), 0, p2.value(), 0]);
    }
    #[test]
    fn feature_lines_split_a_parcel_into_faces() {
        let v = Vector2::new;
        let p = Vector3::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let parcel = add_parcel(&mut doc, s, &[v(0.0, 0.0), v(100.0, 0.0), v(100.0, 50.0), v(0.0, 50.0)], None).unwrap();
        add_feature_line(&mut doc, s, "FL1", &[p(-20.0, 25.0, 5.0), p(120.0, 25.0, 6.0)], None).unwrap();
        add_feature_line(&mut doc, s, "FL2", &[p(50.0, -20.0, 5.0), p(50.0, 70.0, 6.0)], None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-parcel-faces-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        // One parcel over the four parts, listed once per face in the
        // container; its label sits at the mean elevation of its outline
        // (corners at 0, crossings 5.143 to 5.857: 22 / 8).
        let (number, faces) = arch(&back, parcel).parcel_faces().unwrap();
        assert_eq!((number, faces.len()), (1, 4));
        let container = arch(&back, s).typed_handles()[5].0;
        let refs: Vec<u64> = object(&back, Handle::new(container)).unwrap().typed_handles().iter().map(|r| r.0).collect();
        assert_eq!(refs.iter().filter(|r| **r == parcel.value()).count(), 4);
        let record = arch(&back, parcel);
        let (data, start, end) = record.main_stream().unwrap();
        let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
        crate::classes::aec::civil::alignment::class_keys(&mut b).unwrap();
        b.pos += 121;
        for _ in 0..3 {
            b.bit_long().unwrap();
        }
        b.bit_double().unwrap();
        let label = [b.bit_double().unwrap(), b.bit_double().unwrap(), b.bit_double().unwrap()];
        assert_eq!(label[..2], [50.0, 25.0]);
        assert!((label[2] - 2.75).abs() < 1e-9);
        // A lot line across it splits it along the line only; the line
        // takes the feature lines' elevations where it crosses them.
        let (_, made) = add_lot_line(
            &mut back,
            s,
            &[(v(75.0, -10.0), 0.0), (v(75.0, 60.0), 0.0)],
            false,
            None,
        )
        .unwrap();
        assert_eq!(made.len(), 1);
        let (_, left) = arch(&back, parcel).parcel_faces().unwrap();
        let (_, right) = arch(&back, made[0]).parcel_faces().unwrap();
        assert_eq!((left.len(), right.len()), (4, 2));
        assert_eq!(arch(&back, made[0]).parcel_label().map(|l| (l.x, l.y)), Some((87.5, 25.0)));
    }
    #[test]
    fn meeting_parcels_populate_one_site() {
        let v = Vector2::new;
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        // The first ring builds like any parcel.
        let first = add_parcel(&mut doc, s, &[v(0.0, 0.0), v(100.0, 0.0), v(100.0, 50.0), v(0.0, 50.0)], None).unwrap();
        // A plain parcel may not touch it.
        add_parcel(&mut doc, s, &[v(100.0, 0.0), v(200.0, 0.0), v(200.0, 50.0), v(100.0, 50.0)], None).unwrap_err();
        // A meeting parcel shares its edge: the site takes it and the two
        // parcels read back with their rings.
        let made = add_parcel_meeting(&mut doc, s, &[v(100.0, 0.0), v(200.0, 0.0), v(200.0, 50.0), v(100.0, 50.0)], None).unwrap();
        assert_eq!(made.len(), 1);
        // A ring crossing both cuts each along it: the parcels of the
        // parts are written — the cut-off part of each neighbour and the
        // strip the ring closes of its own.
        let cut = add_parcel_meeting(&mut doc, s, &[v(50.0, -10.0), v(150.0, -10.0), v(150.0, 25.0), v(50.0, 25.0)], None).unwrap();
        assert_eq!(cut.len(), 3);
        let path = std::env::temp_dir().join(format!("civil-parcel-meeting-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let records: Vec<(i32, i32, Vec<Vec<Vector3>>)> = back
            .entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL" && a.parcel_site().is_some() => {
                        Some((a.parcel_face().unwrap_or_default().0, a.parcel_face().unwrap_or_default().1, a.profiles.clone()))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        // Five parcels: the two rings' own, and the three parts the cut
        // leaves (the piece below the cut in each, and the strip between).
        assert_eq!(records.len(), 5);
        for (number, _, loops) in &records {
            assert!((*number, loops.len()) >= (1, 1), "parcel {number} carries no ring");
            for loop_ in loops {
                assert_eq!(loop_.first(), loop_.last(), "parcel {number}'s ring is open");
            }
        }
        // The first parcel keeps its number.
        assert!(records.iter().any(|(n, _, _)| *n == arch(&back, first).parcel_face().unwrap().0));
    }

    #[test]
    fn crossing_lot_lines_split_the_parcels() {
        let v = Vector2::new;
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let a = add_alignment_on_site(&mut doc, s, "AL1", &[v(0.0, -50.0), v(100.0, -50.0)], &[], None).unwrap();
        let (_, first) = add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 50.0), w(0.0, 50.0)], true, None).unwrap();
        // A T junction, then a line crossing it: four parcels.
        let (_, second) = add_lot_line(&mut doc, s, &[w(50.0, 0.0), w(50.0, 50.0)], false, None).unwrap();
        let (_, third) = add_lot_line(&mut doc, s, &[w(0.0, 25.0), w(100.0, 25.0)], false, None).unwrap();
        assert_eq!((first.len(), second.len(), third.len()), (1, 1, 2));
        // A plain parcel may not meet another line.
        add_parcel(&mut doc, s, &[v(90.0, 40.0), v(110.0, 40.0), v(110.0, 60.0)], None).unwrap_err();
        let path = std::env::temp_dir().join(format!("civil-lot-lines-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let container = arch(&back, s).typed_handles()[5].0;
        let topology = object(&back, Handle::new(container)).unwrap().topology().unwrap();
        // The rectangle got the four nodes the other lines meet it at.
        assert_eq!(topology.edges[1].len(), 9);
        assert!(topology.edges[1].iter().filter(|p| p.flags & 0x400 != 0).count() == 4);
        let area = |run: &Vec<Vector2>| run.windows(2).map(|w| w[0].cross(&w[1])).sum::<f64>() / 2.0;
        let parcels: Vec<Handle> = first.iter().chain(&second).chain(&third).copied().collect();
        for (i, p) in parcels.iter().enumerate() {
            let (number, face) = arch(&back, *p).parcel_face().unwrap();
            assert_eq!((number, face), (i as i32 + 1, i as i32 + 2));
            let loops = topology.face_polylines(face);
            assert_eq!(loops.len(), 1);
            assert!((area(&loops[0]).abs() - 1250.0).abs() < 1e-9);
        }
        // A line through a parcel's label: the parcel follows its label,
        // the faces left over get new parcels, new faces first.
        let s2 = add_site(&mut back, "Site 2", "").unwrap();
        let (_, p) = add_lot_line(&mut back, s2, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 50.0), w(0.0, 50.0)], true, None).unwrap();
        let (_, more) = add_lot_line(&mut back, s2, &[w(30.0, -20.0), w(30.0, 70.0), w(70.0, 70.0), w(70.0, -20.0)], false, None).unwrap();
        let faces: Vec<(i32, i32)> = p.iter().chain(&more).map(|h| arch(&back, *h).parcel_face().unwrap()).collect();
        assert_eq!(faces, vec![(1, 3), (2, 4), (3, 5), (4, 2)]);
        assert_eq!(arch(&back, more[1]).parcel_label(), Some(v(85.0, 25.0)));
        // The site still takes members; the alignment keeps its edge.
        add_lot_line(&mut back, s, &[w(200.0, 0.0), w(300.0, 0.0), w(300.0, 50.0)], true, None).unwrap();
        assert_eq!(object(&back, Handle::new(container)).unwrap().site_members()[0], a.value());
    }

    #[test]
    fn site_settings_are_written_and_number_the_parcels() {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let mut st = site_settings(&doc, s).unwrap();
        assert_eq!((st.flatten, st.elevation, st.tessellation, st.next_manual, st.next_auto), (false, 5.0, 0.1, 1, 1));
        st.flatten = true;
        st.elevation = 3.5;
        st.tessellation = 0.25;
        st.next_manual = 4;
        st.next_auto = 21;
        set_site_settings(&mut doc, s, &st).unwrap();
        let (_, parcels) = add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 100.0), w(0.0, 100.0)], true, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-site-settings-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let read = site_settings(&back, s).unwrap();
        assert_eq!((read.flatten, read.elevation, read.tessellation, read.next_manual, read.next_auto), (true, 3.5, 0.25, 4, 22));
        let number = match back.get_entity(parcels[0]) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.parcel_face().map(|f| f.0),
                _ => None,
            },
            _ => None,
        };
        assert_eq!(number, Some(21));
    }

    #[test]
    fn parcel_styles_copy_and_parcels_renumber() {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        // The template's parcel styles: `drawing()`'s stand-in nodes are no
        // style records to copy.
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let root = ensure_civil(&mut doc).unwrap();
        ensure_site_styles(&mut doc).unwrap();
        let sites = doc.allocate_handle();
        write_site_node(&mut doc, sites, root, &SiteNode { sites: Vec::new(), own: vec![hard_pointer(0); 3] }).unwrap();
        set_root_entry(&mut doc, KEY_SITES, sites).unwrap();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let source = parcel_style_choices(&doc, "AeccCreateParcelFromObjects").parcel_styles[0].1;
        let copy = add_parcel_style(&mut doc, source, "Copied", "d", "a", "b", 1_800_000_000.0).unwrap();
        let info = parcel_style_info(&doc, copy).unwrap();
        assert_eq!((info.name.as_str(), info.description.as_str(), info.created_by.as_str(), info.modified_by.as_str()), ("Copied", "d", "a", "b"));
        assert!(parcel_style_choices(&doc, "AeccCreateParcelFromObjects").parcel_styles.iter().any(|p| p.1 == copy));
        set_parcel_style_info(&mut doc, copy, "Renamed", "e", "c", 1_800_000_100.0).unwrap();
        assert_eq!(parcel_style_info(&doc, copy).unwrap().name, "Renamed");
        add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 100.0), w(0.0, 100.0)], true, None).unwrap();
        let (_, made) = add_lot_line(&mut doc, s, &[w(50.0, 0.0), w(50.0, 100.0)], false, None).unwrap();
        let mut all: Vec<Handle> = doc.entities().filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.parcel_face().is_some() && a.parcel_site() == Some(s.value()) => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        }).collect();
        all.retain(|h| !made.contains(h));
        all.extend(made);
        renumber_parcels(&mut doc, s, &all, 50, 1).unwrap();
        let mut numbers: Vec<i32> = all.iter().filter_map(|h| match doc.get_entity(*h) {
            Some(EntityType::Extended(x)) => match &x.data { ExtendedEntityData::Civil(a) => a.parcel_face().map(|f| f.0), _ => None },
            _ => None,
        }).collect();
        numbers.sort_unstable();
        assert_eq!(numbers, vec![50, 51]);
        assert_eq!(site_settings(&doc, s).unwrap().next_manual, 1);
    }

    #[test]
    fn parcel_properties_write_and_read_back() {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let (_, parcels) = add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 100.0), w(0.0, 100.0)], true, None).unwrap();
        let p = parcels[0];
        let mut props = parcel_properties(&doc, p).unwrap();
        assert!(props.name.is_none() && !props.pinned);
        props.description = "D".into();
        props.pinned = true;
        set_parcel_properties(&mut doc, p, &props).unwrap();
        let back = parcel_properties(&doc, p).unwrap();
        assert_eq!((back.name.clone(), back.description.as_str(), back.pinned), (None, "D", true));
        props.show_tooltips = !props.show_tooltips;
        set_parcel_properties(&mut doc, p, &props).unwrap();
        assert_eq!(parcel_properties(&doc, p).unwrap().show_tooltips, props.show_tooltips);
        assert!(arch(&doc, p).parcel_face().is_some());
        props.name = Some("N".into());
        set_parcel_properties(&mut doc, p, &props).unwrap();
        assert_eq!(arch(&doc, p).face_name(), Some(("N".into(), "D".into())));
    }

    /// The typed parcel name round-trips over a save and reopen: a
    /// value set, a value replaced by a second write, a 200-character
    /// name, and the parcel given back to its style's name template
    /// (`None`; the empty name writes the same templated form, so the
    /// reader gives `None` for both — the record keeps no own name).
    #[test]
    fn parcel_name_write_and_read_back() {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let (_, parcels) = add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 100.0), w(0.0, 100.0)], true, None).unwrap();
        let p = parcels[0];
        assert!(parcel_properties(&doc, p).unwrap().name.is_none());
        // A value set reads back over a save and reopen.
        set_parcel_name(&mut doc, p, Some("LOT A")).unwrap();
        let back = round_trip(&doc, "parcel-name");
        assert_eq!(parcel_name(&back, p).as_deref(), Some("LOT A"));
        assert_eq!(parcel_properties(&back, p).unwrap().name.as_deref(), Some("LOT A"));
        // A value replaced by a second write.
        set_parcel_name(&mut doc, p, Some("LOT B")).unwrap();
        let back = round_trip(&doc, "parcel-name-2");
        assert_eq!(parcel_name(&back, p).as_deref(), Some("LOT B"));
        // A 200-character name reads back whole.
        let long = "L".repeat(200);
        set_parcel_name(&mut doc, p, Some(long.as_str())).unwrap();
        let back = round_trip(&doc, "parcel-name-long");
        assert_eq!(parcel_name(&back, p).as_deref(), Some(long.as_str()));
        // `None` — and the empty name, which writes the same templated
        // form — read back as no own name (the reader gives `None`).
        set_parcel_name(&mut doc, p, None).unwrap();
        let back = round_trip(&doc, "parcel-name-none");
        assert_eq!(parcel_properties(&back, p).unwrap().name, None);
        set_parcel_name(&mut doc, p, Some("")).unwrap();
        let back = round_trip(&doc, "parcel-name-empty");
        assert_eq!(parcel_properties(&back, p).unwrap().name, None);
    }

    /// The typed parcel address and tax id round-trip over a save and
    /// reopen: a value set, a value replaced by a second write, and the
    /// reader's limits measured — a negative tax id reads back as
    /// written, an empty address as the empty string.
    #[test]
    fn parcel_info_write_and_read_back() {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let (_, parcels) = add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 100.0), w(0.0, 100.0)], true, None).unwrap();
        let p = parcels[0];
        assert_eq!(parcel_info(&doc, p), Some(ParcelInfo::default()));
        // A value set reads back over a save and reopen.
        set_parcel_info(&mut doc, p, "100 Main St", 42).unwrap();
        let back = round_trip(&doc, "parcel-info");
        let info = parcel_info(&back, p).unwrap();
        assert_eq!((info.address.as_deref(), info.tax_id), (Some("100 Main St"), Some(42)));
        // A value replaced by a second write.
        set_parcel_info(&mut doc, p, "200 Other St", 43).unwrap();
        let back = round_trip(&doc, "parcel-info-2");
        let info = parcel_info(&back, p).unwrap();
        assert_eq!((info.address.as_deref(), info.tax_id), (Some("200 Other St"), Some(43)));
        // A negative tax id reads back as written.
        set_parcel_info(&mut doc, p, "200 Other St", -7).unwrap();
        let back = round_trip(&doc, "parcel-info-neg");
        assert_eq!(parcel_info(&back, p).unwrap().tax_id, Some(-7));
        // An empty address reads back as the empty string.
        set_parcel_info(&mut doc, p, "", 43).unwrap();
        let back = round_trip(&doc, "parcel-info-empty");
        let info = parcel_info(&back, p).unwrap();
        assert_eq!((info.address.as_deref(), info.tax_id), (Some(""), Some(43)));
    }

    /// A handle that is not a parcel this crate writes is refused, by
    /// name (`DxfError::Parse`): a handle with no record, and the site
    /// record — an `AECC_PARCEL` that is no parcel of a site.
    #[test]
    fn the_parcel_setters_refuse_a_handle_that_is_no_parcel() {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let (_, parcels) = add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 100.0), w(0.0, 100.0)], true, None).unwrap();
        let stranger = doc.allocate_handle();
        assert!(matches!(set_parcel_name(&mut doc, stranger, Some("X")), Err(DxfError::Parse(_))));
        assert!(matches!(set_parcel_info(&mut doc, stranger, "A", 1), Err(DxfError::Parse(_))));
        assert!(matches!(set_parcel_name(&mut doc, s, Some("X")), Err(DxfError::Parse(_))));
        assert!(matches!(set_parcel_info(&mut doc, s, "A", 1), Err(DxfError::Parse(_))));
        assert!(parcel_properties(&doc, parcels[0]).is_some(), "the refusals wrote nothing");
    }

    #[test]
    fn an_empty_lot_line_takes_an_edge_and_no_parcel() {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 100.0), w(0.0, 100.0)], true, None).unwrap();
        let empty = add_empty_lot_line(&mut doc, s, None).unwrap();
        let (_, parcels) = add_lot_line(&mut doc, s, &[w(50.0, 0.0), w(50.0, 100.0)], false, None).unwrap();
        assert_eq!(parcels.len(), 1);
        let (_, members, _, _, _) = members_of(&mut doc, s).unwrap();
        let m = members.iter().find(|m| m.handle == empty.value()).unwrap();
        assert!(m.path.is_empty());
    }

    #[test]
    fn attached_lot_lines_keep_their_records() {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(600.0, 0.0), w(600.0, 300.0), w(0.0, 300.0)], true, None).unwrap();
        let slide = LotLineOptions { attach: Some((0.0, 0.0)), ..LotLineOptions::default() };
        let (first, _) = add_lot_line_with(&mut doc, s, &[w(150.0, 0.0), w(150.0, 300.0)], false, None, &slide).unwrap();
        let swing = LotLineOptions { attach: Some((-0.5, 4.0)), ..LotLineOptions::default() };
        let (second, _) = add_lot_line_with(&mut doc, s, &[w(400.0, 0.0), w(300.0, 300.0)], false, None, &swing).unwrap();
        let path = std::env::temp_dir().join(format!("civil-attached-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let a = lot_line_attachment(&back, first).unwrap();
        let b = lot_line_attachment(&back, second).unwrap();
        assert_eq!((a.key, a.index, a.angle), (1, 1.0, 0.0));
        assert_eq!((b.key, b.index, b.angle), (2, 4.0, -0.5));
        // The records' references to the container are not members.
        let members: Vec<usize> = back.objects.values().filter_map(|o| match o {
            crate::objects::ObjectType::Civil(a) if a.owner.value() == s.value() && a.topology().is_some() => Some(a.site_members().len()),
            _ => None,
        }).collect();
        assert_eq!(members, vec![3]);
        // Moving the slide line keeps it attached at its new angle; a
        // fixed line added later leaves both records as they are.
        set_lot_line(&mut back, first, &[(vec![w(100.0, 0.0), w(200.0, 300.0)], false)], Some(0.3)).unwrap();
        add_lot_line(&mut back, s, &[w(0.0, 150.0), w(50.0, 150.0)], false, None).unwrap();
        let a = lot_line_attachment(&back, first).unwrap();
        assert_eq!((a.key, a.angle), (1, 0.3));
        assert_eq!(lot_line_attachment(&back, second).map(|b| b.key), Some(2));
        // Without an angle it turns fixed.
        set_lot_line(&mut back, second, &[(vec![w(400.0, 0.0), w(400.0, 300.0)], false)], None).unwrap();
        assert!(lot_line_attachment(&back, second).is_none());
    }

    #[test]
    fn alignments_and_lot_lines_split_each_other() {
        let v = Vector2::new;
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        add_alignment_on_site(&mut doc, s, "AL1", &[v(-20.0, 25.0), v(120.0, 25.0)], &[], None).unwrap();
        // A rectangle across the alignment: two parcels, the lower half
        // first (its first segment's side).
        let (_, first) = add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 50.0), w(0.0, 50.0)], true, None).unwrap();
        assert_eq!(first.len(), 2);
        // An alignment across both: two more parcels, numbered on.
        add_alignment_on_site(&mut doc, s, "AL2", &[v(50.0, -20.0), v(50.0, 70.0)], &[], None).unwrap();
        // Two alignments closing a loop make a parcel of it.
        add_alignment_on_site(&mut doc, s, "AL3", &[v(200.0, 0.0), v(300.0, 0.0), v(300.0, 50.0)], &[VertexCurve::None], None).unwrap();
        add_alignment_on_site(&mut doc, s, "AL4", &[v(300.0, 50.0), v(200.0, 50.0), v(200.0, 0.0)], &[VertexCurve::None], None).unwrap();
        let mut labels: Vec<(i32, i32, Vector2)> = doc
            .entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.parcel_site().is_some() => a.parcel_face().zip(a.parcel_label()).map(|((n, f), l)| (n, f, l)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        labels.sort_by_key(|l| l.0);
        assert_eq!(labels, vec![(1, 2, v(25.0, 37.5)), (2, 3, v(25.0, 12.5)), (3, 4, v(75.0, 12.5)), (4, 5, v(75.0, 37.5)), (5, 6, v(250.0, 25.0))]);
    }

    #[test]
    fn arcs_split_where_lines_meet() {
        let v = Vector2::new;
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        // A rectangle whose first side is an arc of bulge 0.5 (down to -25).
        let (_, first) = add_lot_line(&mut doc, s, &[(v(0.0, 0.0), 0.5), w(100.0, 0.0), w(100.0, 50.0), w(0.0, 50.0)], true, None).unwrap();
        let (_, more) = add_lot_line(&mut doc, s, &[w(50.0, -40.0), w(50.0, 70.0)], false, None).unwrap();
        assert_eq!((first.len(), more.len()), (1, 1));
        let container = arch(&doc, s).typed_handles()[5].0;
        let edge = &object(&doc, Handle::new(container)).unwrap().topology().unwrap().edges[0];
        // The arc's two halves: each a quarter of the sweep.
        let half = (0.5_f64.atan() / 2.0).tan();
        assert!((edge[0].bulge - half).abs() < 1e-12 && (edge[1].bulge - half).abs() < 1e-12);
        assert!((edge[1].point - v(50.0, -25.0)).length() < 1e-9);
        // A line crossing both halves; the site still takes members (its
        // arcs read whole).
        add_lot_line(&mut doc, s, &[w(-10.0, -10.0), w(110.0, -10.0)], false, None).unwrap();
        add_lot_line(&mut doc, s, &[w(0.0, 25.0), w(100.0, 25.0)], false, None).unwrap();
    }

    /// A root written from made-up values decodes to what went in (the
    /// writer is the reader's inverse), and its main stream is the frame
    /// the topology module's tests pin: the collection key, the one
    /// reference word, the empty container body and the fixed closing.
    #[test]
    fn a_feature_style_root_reencodes_what_it_decodes() {
        let root = FeatureStyleRoot {
            children: vec![0x3A7],
            guids: vec!["0f1e2d3c4b5a69788796a5b4c3d2e1f0".into()],
            reference_words: vec![0x8000_020Bu32 as i32],
        };
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let (owner, handle) = (doc.allocate_handle(), doc.allocate_handle());
        write_feature_style_root(&mut doc, handle, owner, &root).unwrap();
        let o = object(&doc, handle).expect("the root record").clone();
        assert_eq!(o.feature_style_root().as_ref(), Some(&root), "the written root decodes");
        let (data, start, end) = fields_of(&o).expect("the record's main stream");
        // The frame `topology::tests::root_bytes` builds, past its
        // version word: the bodies compare, 303 bits.
        let (frame, bits) =
            crate::classes::aec::civil::topology::tests::root_bytes(30, &root.reference_words, (1, 0), 0, 3);
        assert_eq!(end - start, bits - 18, "the main-stream width");
        for i in 0..bits - 18 {
            let want = (frame[(18 + i) / 8] >> (7 - (18 + i) % 8)) & 1;
            let got = (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1;
            assert_eq!(got, want, "bit {i}");
        }
    }

    /// The live corpus's root (Assembly-2a.dwg's handle 0x112F, behind
    /// `ACADRUST_CIVIL_TUTORIALS_DIR`, the #852 pattern): writing what
    /// the reader decodes gives the recorded main stream back bit for
    /// bit.
    #[test]
    fn the_live_feature_style_root_reencodes_bit_for_bit() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let path = std::path::Path::new(&dir).join("Assembly-2a.dwg");
        if !path.exists() {
            return;
        }
        let doc = DwgReader::from_file(&path).unwrap().read().unwrap();
        let arch = match doc.objects.get(&Handle::new(0x112f)) {
            Some(crate::objects::ObjectType::Civil(a)) => a.clone(),
            _ => panic!("Assembly-2a carries the feature-style root 0x112f"),
        };
        let root = arch.feature_style_root().expect("the recorded root decodes");
        let (want, ws, we) = arch.main_stream().expect("the recorded main stream");
        let mut out = CadDocument::new();
        out.version = DxfVersion::AC1032;
        let (owner, handle) = (out.allocate_handle(), out.allocate_handle());
        write_feature_style_root(&mut out, handle, owner, &root).unwrap();
        let written = object(&out, handle).expect("the root record").clone();
        let (data, start, end) = fields_of(&written).expect("the written main stream");
        // `fields_of` reads past the version word, the recorded body's
        // first 18 bits (`BS 0x04BE`): the bodies compare.
        assert_eq!(end - start, we - ws - 18, "the main-stream width");
        for i in 0..end - start {
            let want_bit = (want[(ws + 18 + i) / 8] >> (7 - (ws + 18 + i) % 8)) & 1;
            let got_bit = (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1;
            assert_eq!(got_bit, want_bit, "bit {i}");
        }
    }

    /// The parcels of a drawing (their handles, in handle order): the
    /// `AECC_PARCEL` entities the site operations leave.
    fn parcels_of(doc: &CadDocument) -> Vec<Handle> {
        let mut out: Vec<Handle> = Vec::new();
        for e in doc.entities() {
            if let EntityType::Extended(x) = e {
                if let ExtendedEntityData::Civil(a) = &x.data {
                    // The parcels' container record carries the same
                    // class name and no parts of its own.
                    if a.dxf_name == "AECC_PARCEL" && a.parcel_entries().is_some() {
                        out.push(x.common.handle);
                    }
                }
            }
        }
        out.sort();
        out
    }

    /// A site whose rectangle is crossed twice: the four parcels of the
    /// crossing test, with the lot line segments kept.
    fn crossed() -> (CadDocument, Handle, Handle, Handle, Vec<Handle>) {
        let w = |x: f64, y: f64| (Vector2::new(x, y), 0.0);
        let mut doc = drawing();
        let s = add_site(&mut doc, "Site 1", "").unwrap();
        let (bottom, first) = add_lot_line(&mut doc, s, &[w(0.0, 0.0), w(100.0, 0.0), w(100.0, 50.0), w(0.0, 50.0)], true, None).unwrap();
        let (t_seg, second) = add_lot_line(&mut doc, s, &[w(50.0, 0.0), w(50.0, 50.0)], false, None).unwrap();
        let (_, third) = add_lot_line(&mut doc, s, &[w(0.0, 25.0), w(100.0, 25.0)], false, None).unwrap();
        let parcels: Vec<Handle> = first.iter().chain(&second).chain(&third).copied().collect();
        assert_eq!(parcels_of(&doc), {
            let mut p = parcels.clone();
            p.sort();
            p
        });
        (doc, s, bottom, t_seg, parcels)
    }

    /// The parcel union: the destination takes the joined parcels' parts,
    /// the joined records go, the lot lines stay, and the file round
    /// trips; the dissolve gives every part a parcel again, numbered
    /// after the site's highest number.
    #[test]
    fn a_parcel_union_takes_the_joined_parts_and_dissolves_back() {
        let (mut doc, _s, .., parcels) = crossed();
        let (destination, joined) = (parcels[0], [parcels[1], parcels[2]]);
        union_parcels(&mut doc, destination, &joined).unwrap();
        for h in joined {
            assert!(doc.get_entity(h).is_none(), "the joined record {h:?} goes");
        }
        assert!(doc.get_entity(destination).is_some());
        let left = parcels_of(&doc);
        assert_eq!(left.len(), 2);
        assert!(left.contains(&destination));
        // The lot lines stay.
        assert!(doc.get_entity(parcels_of(&doc)[0]).is_some());
        // The union reads back through a file round trip.
        let path = std::env::temp_dir().join(format!("civil-parcel-union-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(parcels_of(&back).len(), 2);
        assert_eq!(parcel_name(&back, destination), parcel_name(&doc, destination));
        // The dissolve: each part a parcel again, numbered after the max.
        let made = dissolve_parcel_union(&mut doc, destination, None).unwrap();
        // The union held three parts (the destination's own and the two
        // joined): each part a parcel again.
        assert_eq!(made.len(), 3);
        assert!(doc.get_entity(destination).is_none());
        let after = parcels_of(&doc);
        assert_eq!(after.len(), 4);
        let numbers: Vec<i32> = made
            .iter()
            .map(|h| match doc.get_entity(*h) {
                Some(EntityType::Extended(x)) => match &x.data {
                    ExtendedEntityData::Civil(a) => a.parcel_face().map(|f| f.0),
                    _ => None,
                },
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .expect("the dissolved parcels read");
        assert!(numbers.iter().all(|n| *n > 0), "numbered {numbers:?}");
        // Every dissolved parcel has a label point on its own part.
        for h in &made {
            let label = match doc.get_entity(*h) {
                Some(EntityType::Extended(x)) => match &x.data {
                    ExtendedEntityData::Civil(a) => a.parcel_label(),
                    _ => None,
                },
                _ => None,
            };
            assert!(label.is_some(), "parcel {h:?} keeps a label location");
        }
    }

    /// A parcel is taken by a point inside it, and no point outside the
    /// site's parcels takes one.
    #[test]
    fn a_parcel_is_taken_by_a_point_inside_it() {
        let v = Vector2::new;
        let (doc, _, _, _, parcels) = crossed();
        let inside = parcel_at(&doc, v(10.0, 10.0)).expect("the bottom left parcel");
        assert!(parcels.contains(&inside), "{inside:?} among the four");
        let also = parcel_at(&doc, v(75.0, 40.0)).expect("the upper right parcel");
        assert!(parcels.contains(&also));
        assert_ne!(also, inside);
        assert_eq!(parcel_at(&doc, v(-10.0, -10.0)), None);
        // A point on the crossing line's seam takes one of its parcels.
        assert!(parcel_at(&doc, v(50.0, 10.0)).is_some());
    }

    /// A piece of a crossed lot line is removed: the piece's entity goes,
    /// the surviving pieces stay, and the file round trips.
    #[test]
    fn a_piece_of_a_crossed_lot_line_is_removed() {
        let (mut doc, _, _, t_line, _) = crossed();
        let pieces = lot_line_pieces(&doc, t_line).expect("the T line reads");
        assert_eq!(pieces.len(), 2, "crossed once: two pieces");
        // The surviving run rewrites the line's own record (None), a
        // second surviving run would take a new record (Some).
        let removed = remove_lot_line_piece(&mut doc, t_line, 0).unwrap();
        assert!(removed.is_none());
        assert!(doc.get_entity(t_line).is_some(), "the line stands, rewritten to its surviving piece");
        let after = lot_line_pieces(&doc, t_line).expect("the line still reads");
        assert_eq!(after.len(), 1);
        // The surviving piece stands; the rewritten line re-bases its
        // station at its own first point (the piece's `station` is the
        // distance along the line from the line's first point).
        assert_eq!((after[0].start, after[0].end, after[0].bulge, after[0].length), (pieces[1].start, pieces[1].end, pieces[1].bulge, pieces[1].length));
        assert_eq!(after[0].station, 0.0);
        let path = std::env::temp_dir().join(format!("civil-lot-piece-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let read = lot_line_pieces(&back, t_line).expect("the line survives the round trip");
        assert_eq!(read.len(), 1);
        assert_eq!((read[0].start, read[0].end, read[0].bulge, read[0].length), (pieces[1].start, pieces[1].end, pieces[1].bulge, pieces[1].length));
    }
    /// What the application changes when a parcel is erased (the
    /// 2026-12-13 user-click pair; the drawing is read under
    /// `PARCELOPS_CAP_DIR` — no captured bytes in the repository). The
    /// mapped delta, every fact read from the pair:
    ///
    /// * the erased parcel's record is REMOVED from the drawing — the
    ///   saved file carries no tombstone record;
    /// * the site's record changes in a few body bits (its member
    ///   list);
    /// * ONE lot line the erased parcel shared changes two body bits in
    ///   the family's unnamed region (its references stand) — the
    ///   application's solver marks the freed side;
    /// * the parcel↔lot-line association is saved NOWHERE typed: the
    ///   parcels' records reference no lot line and the lot lines'
    ///   records reference no parcel, so which side the solver freed is
    ///   not derivable from any record's typed input;
    /// * the node of the sites, the site's numbering counters and every
    ///   other parcel record stand (the other records' body changes are
    ///   the application's per-save stamp alone).
    ///
    /// The erase therefore stays a NAMED GAP: not written — a writer
    /// would have to derive the lot line's unnamed two bits, and no
    /// record's typed input names them — with this capture as the
    /// record of that (the test pins the tight pair's rule below: no
    /// lot line rebuilt, one body changed in two bits, references
    /// standing). The captured drawing holds no label or table of the
    /// erased parcel, so their fate on an erase is not on record
    /// either.
    #[test]
    fn the_captured_parcel_erase_maps_what_the_application_changes() {
        let Some(dir) = std::env::var_os("PARCELOPS_CAP_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let open = |name: &str| DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        let before = open("P1_mov_SITE");
        let after = open("P2_erase_done");
        let parcels = |doc: &CadDocument| {
            let mut v: Vec<(Handle, String)> = doc
                .entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL" && a.parcel_site().is_some() => {
                            Some((x.common.handle, parcel_name(doc, x.common.handle).unwrap_or_default()))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            v.sort_by_key(|(h, ..)| h.value());
            v
        };
        let bp = parcels(&before);
        let ap = parcels(&after);
        assert_eq!(bp.len() - ap.len(), 1, "the erase removes exactly one parcel record");
        assert!(
            !ap.iter().any(|(h, _)| h == &bp[0].0),
            "the erased parcel's record is gone from the drawing"
        );
        // every surviving parcel keeps its record and its site; the site
        // record itself changed (its member list) and no other parcel
        // record changed beyond the per-save stamp (same body length).
        let site_of = |doc: &CadDocument, h: Handle| match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.parcel_site().unwrap(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let body_len = |doc: &CadDocument, h: Handle| match doc.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.main_stream().map(|(_, s, e)| e - s).unwrap(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        for (h, _) in &ap {
            assert!(bp.iter().any(|(bh, _)| bh == h), "{h:X}: a surviving parcel has no before record");
            assert_eq!(
                site_of(&before, *h),
                site_of(&after, *h),
                "{h:X}: its site stands"
            );
            assert_eq!(body_len(&before, *h), body_len(&after, *h), "{h:X}: only the per-save stamp differs");
        }
        // the sites node stands
        let node_before = root_node(&before, KEY_SITES).unwrap();
        let node_after = root_node(&after, KEY_SITES).unwrap();
        assert_eq!(node_before, node_after, "the node of the sites stands");
        // the erased parcel's labels/tables: the captured drawing has none
        let labels = |doc: &CadDocument| {
            doc.entities()
                .filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL_SEGMENT_LABEL" || a.dxf_name == "AECC_PARCEL_SEGMENT_TABLE")))
                .count()
        };
        assert_eq!(labels(&before), 0, "the capture holds no label or table of the erased parcel");
        // the tight pair's rule (the application's own click stages):
        // no lot line record is rebuilt, exactly one lot line's body
        // changes in two bits with its references standing, and the
        // parcel↔lot-line association is saved nowhere typed in either
        // stage — the derivation blocker the named gap above records.
        let tight_before = open("P2_erase");
        let tight_after = open("P2_erase_done");
        let segment_bodies = |doc: &CadDocument| {
            doc.entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL_SEGMENT" => {
                            let (data, s, e) = a.main_stream().unwrap();
                            let body = (s..e).map(|p| (data[p / 8] >> (7 - p % 8)) & 1).collect::<Vec<u8>>();
                            Some((x.common.handle.value(), (body, a.typed_handles())))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let seg_before = segment_bodies(&tight_before);
        let seg_after = segment_bodies(&tight_after);
        assert_eq!(seg_before.len(), seg_after.len(), "the erase rebuilds no lot line record");
        let changed: Vec<u64> = seg_before
            .iter()
            .filter(|(h, (b, _))| seg_after.get(h).is_some_and(|(a, _)| a != b))
            .map(|(h, _)| *h)
            .collect();
        assert_eq!(changed.len(), 1, "exactly one lot line's body changes");
        assert_eq!(seg_before[&changed[0]].1, seg_after[&changed[0]].1, "the changed lot line's references stand");
        let diff_bits = seg_before[&changed[0]]
            .0
            .iter()
            .zip(&seg_after[&changed[0]].0)
            .filter(|(x, y)| x != y)
            .count();
        assert_eq!(diff_bits, 2, "the solver's mark is two body bits");
        let no_parcel_segment_links = |doc: &CadDocument, what: &str| {
            let mut parcels = std::collections::BTreeSet::new();
            let mut segments = std::collections::BTreeSet::new();
            for e in doc.entities() {
                if let EntityType::Extended(x) = e {
                    if let ExtendedEntityData::Civil(a) = &x.data {
                        if a.dxf_name == "AECC_PARCEL" && a.parcel_site().is_some() {
                            parcels.insert(x.common.handle.value());
                        } else if a.dxf_name == "AECC_PARCEL_SEGMENT" {
                            segments.insert(x.common.handle.value());
                        }
                    }
                }
            }
            for e in doc.entities() {
                if let EntityType::Extended(x) = e {
                    if let ExtendedEntityData::Civil(a) = &x.data {
                        let h = x.common.handle.value();
                        for (v, _) in a.typed_handles() {
                            if parcels.contains(&h) {
                                assert!(!segments.contains(&v), "{what}: the parcel {h:X} references the lot line {v:X}");
                            }
                            if segments.contains(&h) {
                                assert!(!parcels.contains(&v), "{what}: the lot line {h:X} references the parcel {v:X}");
                            }
                        }
                    }
                }
            }
        };
        no_parcel_segment_links(&tight_before, "before");
        no_parcel_segment_links(&tight_after, "after");
    }
    /// What the application changes when a parcel is moved onto another
    /// site (the 2026-12-13 user-click pair: the application's typed
    /// interface refuses the operation, the user created a site and moved
    /// one parcel; the drawing is read under `PARCELOPS_CAP_DIR` — no
    /// captured bytes in the repository). The mapped delta, every fact
    /// read from the pair:
    ///
    /// * a NEW site record (named, with the drawing's default settings),
    ///   whose record carries a fifth, NON-EMPTY text slot — the
    ///   creating user's stamp, session data no writer derives; the
    ///   crate's [`add_site`] writes a four-text form and the two
    ///   records' bodies differ, so the application's site record is
    ///   not this crate's create form;
    /// * the moved parcel is NOT edited in place: its record is erased
    ///   and REBUILT at a new handle under the new site (same name, same
    ///   style slots, a DIFFERENT class body), so no in-place
    ///   `move_parcel_to_site` update reproduces the application's
    ///   record;
    /// * the application's re-solve ERASES two further parcels of the
    ///   source site (no other parcel record changes), an outcome of the
    ///   application's site solver that no typed input derives;
    /// * one lot line of the source site is rebuilt (identical class
    ///   body, new owner), the site's record changes in a few body bits
    ///   (its member list) and the node of the sites grows to carry the
    ///   new site's entries;
    /// * neither site's numbering counters move.
    ///
    /// The move therefore stays a NAMED GAP: not written, with this
    /// capture as the record of what a writer would have to derive.
    #[test]
    fn the_captured_site_move_maps_what_the_application_changes() {
        let Some(dir) = std::env::var_os("PARCELOPS_CAP_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let open = |name: &str| DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        let before = open("P1_mov_SITE");
        let after = open("P1_mov_SITE_done");
        let sites_of = |doc: &CadDocument| {
            let mut v: Vec<(Handle, String)> = doc
                .entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Civil(a)
                            if a.dxf_name == "AECC_PARCEL" && a.parcel_site().is_none() =>
                        {
                            Some((x.common.handle, parcel_name(doc, x.common.handle).unwrap_or_default()))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            v.sort_by_key(|a| a.0.value());
            v
        };
        let parcels_of = |doc: &CadDocument| {
            let mut v: Vec<(Handle, String, u64)> = doc
                .entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL" => {
                            let site = a.parcel_site()?;
                            Some((x.common.handle, parcel_name(doc, x.common.handle).unwrap_or_default(), site))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            v.sort_by_key(|a| a.0.value());
            v
        };
        let before_sites = sites_of(&before);
        let after_sites = sites_of(&after);
        assert_eq!(before_sites.len(), 1, "the capture starts with one site");
        assert_eq!(after_sites.len(), 2, "the move adds one site");
        let old_site = before_sites[0].0;
        let new_site = after_sites.iter().map(|&(h, _)| h).find(|&h| h != old_site).unwrap();
        let before_parcels = parcels_of(&before);
        let after_parcels = parcels_of(&after);
        // the moved parcel: the one parcel of the new site; its name
        // names the before record it replaces
        let moved = after_parcels.iter().filter(|(_, _, s)| *s == new_site.value()).cloned().collect::<Vec<_>>();
        assert_eq!(moved.len(), 1, "exactly one parcel moved");
        let (moved_handle, moved_name, _) = moved[0].clone();
        let old_moved = before_parcels.iter().filter(|(_, n, _)| *n == moved_name).cloned().collect::<Vec<_>>();
        assert_eq!(old_moved.len(), 1, "the moved parcel's name is unique");
        let (old_moved_handle, _, _) = old_moved[0].clone();
        assert_ne!(moved_handle, old_moved_handle, "the moved parcel is rebuilt at a new handle");
        // the same name stands; the style slots stand; the body differs
        let bits_of = |doc: &CadDocument, h: Handle| -> String {
            match doc.get_entity(h) {
                Some(EntityType::Extended(x)) => match &x.data {
                    ExtendedEntityData::Civil(a) => {
                        let (d, s, e) = a.main_stream().unwrap();
                        (s..e).map(|p| char::from(b'0' + ((d[p / 8] >> (7 - p % 8)) & 1))).collect()
                    }
                    _ => panic!(),
                },
                _ => panic!(),
            }
        };
        let refs_of = |doc: &CadDocument, h: Handle| -> Vec<(u64, u8)> {
            match doc.get_entity(h) {
                Some(EntityType::Extended(x)) => match &x.data {
                    ExtendedEntityData::Civil(a) => a.typed_handles(),
                    _ => panic!(),
                },
                _ => panic!(),
            }
        };
        assert_ne!(bits_of(&before, old_moved_handle), bits_of(&after, moved_handle), "the rebuild changes the class body");
        assert_eq!(refs_of(&after, moved_handle)[1].0, new_site.value(), "the rebuilt record's site slot is the new site");
        // the app's solve erases two further parcels of the source site
        let after_names = after_parcels.iter().map(|(_, n, _)| n.clone()).collect::<Vec<_>>();
        let erased = before_parcels.iter().filter(|(h, n, _)| *h != old_moved_handle && !after_names.iter().any(|an| an == n) && !after_parcels.iter().any(|(ah, _, _)| ah == h)).count();
        assert_eq!(erased, 2, "the re-solve erases two further parcels");
        // every surviving parcel record keeps its handle and its site
        for (h, _, _s) in after_parcels.iter().filter(|(_, _, s)| *s == old_site.value()) {
            let old = before_parcels.iter().find(|(bh, _, _)| bh == h).unwrap_or_else(|| panic!("{h:X}: a parcel of the after drawing has no before record"));
            assert_eq!(old.2, old_site.value(), "{h:X}: its site stands");
        }
        // neither site renumbers
        for (h, _) in before_sites.iter().chain(after_sites.iter()) {
            let st = site_settings(&before, *h).or_else(|| site_settings(&after, *h));
            assert!(st.is_some(), "{h:X}: the site's settings read");
            if let Some(st) = st {
                assert_eq!((st.next_manual, st.next_auto), (1, 1), "{h:X}: no renumbering");
            }
        }
        // the new site's record: the named non-derivation. The
        // application's record carries a fifth, non-empty text (the
        // creating user's stamp); this crate's add_site writes a
        // four-text form whose body differs.
        let a = match after.get_entity(new_site) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a,
                _ => panic!(),
            },
            _ => panic!(),
        };
        let texts = a.decode().strings;
        assert_eq!(texts.first().map(String::as_str), Some("AeccImpFace"));
        assert!(texts.len() >= 5 && !texts[4].is_empty(), "the application stamps its creating user");
        let name = texts[2].clone();
        let mut crate_form = before.clone();
        let crate_site = add_site(&mut crate_form, &name, "").unwrap();
        let crate_texts = arch(&crate_form, crate_site).decode().strings;
        assert_eq!(crate_texts.len(), 4, "the crate's create form names the site, no user stamp");
        assert_ne!(bits_of(&after, new_site), bits_of(&crate_form, crate_site), "the application's site record is not this crate's create form");
    }
}

#[cfg(test)]
mod face_ring_tests {
    use super::joined;

    /// Sides given in any order come out as a closed ring, each node with
    /// the bulge of the side that starts there; a second loop is a ring of
    /// its own.
    #[test]
    fn a_ring_keeps_the_bulge_of_each_side() {
        let p = |n: i32, x: f64, y: f64| (n, [x, y, f64::from(n)]);
        let (a, b, c, d) = (p(1, 0.0, 0.0), p(2, 10.0, 0.0), p(3, 0.0, 10.0), p(4, 50.0, 0.0));
        let (e, f) = (p(5, 60.0, 0.0), p(6, 50.0, 10.0));
        let rings = joined(vec![(d, e, 0.0), (e, f, -0.2), (f, d, 0.0), (b, c, 0.41), (c, a, 0.0), (a, b, 0.0)]);
        assert_eq!(rings, vec![vec![(a.1, 0.0), (b.1, 0.41), (c.1, 0.0), (a.1, 0.0)], vec![(f.1, 0.0), (d.1, 0.0), (e.1, -0.2), (f.1, 0.0)]]);
    }
}
