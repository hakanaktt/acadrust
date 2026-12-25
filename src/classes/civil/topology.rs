//! Site topology: the graph Civil 3D keeps for a site (in its container,
//! an `AECC_FEATURE_STYLE` record) and for each siteless alignment (its
//! companion). Nodes are points; edges run through nodes, each vertex
//! naming the faces on both sides of the segment that starts there. Face 1
//! is the site's outside; the parcels are the other faces.
//!
//! ```text
//! nodes: BL next free id, BL n, BL first id,
//!        n x { BD x, BD y, BD z, 3 bits 010, BL next id (0 last) }
//! edges: two head words, then per slot either BL 2 (a free slot: its
//!        member left) or BL 0, BL edge id, BL flags, BL n, BL 0,
//!        n x { BL kind (0 line, 1 arc, 2 last), BL flags, BL node,
//!        BL face a, BL face b, [arc: BD bulge, BL 0] },
//!        BL m, m x BL, BL 0 x 3
//!
//! The two head words come in two recorded forms, told apart by their own
//! bytes (see [`edges`]): the standard `(next free id, slots)` with
//! slots < next free id, and a count-form `(count, count)` whose words are
//! equal — the corridor-target site containers (Corridor-2a/2b).
//! ```
//!
//! A feature line is an edge of its site's topology with its elevations in
//! the nodes' z; alignments keep z 0.

use super::bits::Bits;
use crate::entities::acis::{SabReader, SatDocument};
use crate::types::{Vector2, Vector3};

/// Points of the segment from `a` to `b` with `bulge` (`tan(sweep / 4)`,
/// positive to the left), `a` included, `b` not.
fn segment_points(a: Vector2, b: Vector2, bulge: f64) -> Vec<Vector2> {
    if bulge.abs() < 1e-12 {
        return vec![a];
    }
    let sweep = 4.0 * bulge.atan();
    let chord = b - a;
    let radius = chord.length() / (2.0 * (sweep / 2.0).sin().abs());
    // The centre is to the left of the chord for a left (positive) turn.
    let mid = (a + b) * 0.5;
    let normal = Vector2::new(-chord.y, chord.x) * (1.0 / chord.length());
    let rise = radius * (sweep / 2.0).cos().abs();
    let side = if sweep.abs() < std::f64::consts::PI { 1.0 } else { -1.0 } * bulge.signum();
    let center = mid + normal * (rise * side);
    let a0 = (a.y - center.y).atan2(a.x - center.x);
    let n = ((sweep.abs() * radius).ceil() as usize).clamp(4, 2048);
    (0..n)
        .map(|i| {
            let t = a0 + sweep * i as f64 / n as f64;
            center + Vector2::new(t.cos(), t.sin()) * radius
        })
        .collect()
}

/// One vertex of a topology edge.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TopologyVertex {
    pub point: Vector2,
    /// Elevation of the node (0 on alignments).
    pub z: f64,
    /// The vertex's flags; see [`Self::is_elevation_point`].
    pub flags: i32,
    /// Faces on the two sides of the segment starting here (0 at the last
    /// vertex, or where the record keeps no faces).
    pub faces: (i32, i32),
    /// `tan(sweep / 4)` of an arc starting here, positive to the left.
    pub bulge: f64,
    /// The node's id in the container.
    pub node: i32,
    /// An elevation point's key in the container's table of elevation
    /// points (0 for other vertices).
    pub key: i32,
}

impl TopologyVertex {
    /// A feature line's elevation point (a vertex that only sets an
    /// elevation between two PIs) rather than a PI.
    pub fn is_elevation_point(&self) -> bool {
        self.flags & 0x40_0000 != 0
    }

    /// A point a grading split its feature line at (where one of the
    /// line's gradings starts or ends): neither a PI nor an elevation
    /// point; its elevation follows the line's (measured: a pad's line
    /// graded from 20 to 100 m keeps the two points with bit 0x400 and
    /// without the PIs' bit 0x2; the application lists them with their
    /// own mark and their elevation read-only).
    pub fn is_grading_break(&self) -> bool {
        self.flags & 0x402 == 0x400 && !self.is_elevation_point()
    }
}

/// A site's or alignment's topology: its edges as vertex runs.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Topology {
    pub edges: Vec<Vec<TopologyVertex>>,
    /// The next free node id and elevation point key the container
    /// records (the application does not reuse ids of removed nodes).
    pub next_node: i32,
    pub next_key: i32,
    /// The flags of the container's first (outside) face, 0 without faces.
    pub outside_face_flags: i32,
    /// Each edge's flags (bit 0 a closed edge).
    pub edge_flags: Vec<i32>,
    /// Each edge's id in the container (its member's number), in the
    /// order of `edges` (the container's hash order: see
    /// `create::site::write_container`).
    pub edge_ids: Vec<i32>,
    /// The ids of the container's faces in the order it lists them (1 the
    /// outside face).
    pub face_ids: Vec<i32>,
    /// Each face's flags word, in the order of `face_ids` (the outside
    /// face's is also `outside_face_flags`).
    pub face_flags: Vec<i32>,
    /// The outside face's entries (node id, index of the half-edge among
    /// the node's).
    pub outside_entries: Vec<(i32, i32)>,
    /// Each face's entries, in the order of `face_ids`.
    pub face_entries: Vec<Vec<(i32, i32)>>,
    /// The next free edge id and face id the container records (the
    /// application does not reuse the ids of removed members and faces).
    pub next_edge: i32,
    pub next_face: i32,
    /// The positions, among the edge list's slots, of the slots a removed
    /// member left (a lone `BL 2`).
    pub vacant_slots: Vec<usize>,
    /// Each edge's elevation-point key list and three closing lists, in
    /// the order of `edges` (see `edge_body`).
    pub closing_lists: Vec<[Vec<i32>; 4]>,
    /// The lot lines the parcel layout tools attached (slide, swing and
    /// free form lines), and the next free id of the container's records
    /// of them.
    pub attachments: Vec<LotLineAttachment>,
    pub attachment_next: i32,
}

/// A lot line the parcel layout tools attached to its parcel: Slide Line,
/// Swing Line and Free Form lines (Slide Line - Edit and Swing Line - Edit
/// take only these). The container keeps one record per line,
/// `BL id, BL 0, BL id, BL 0x305, BD angle, BL key, BL 0, BL edge, BL 1`,
/// and an entry of its table of keys, `BL key, BL 15, BD index, 17 bits,
/// BL key, BL 0, BL 0`. Measured on a 600 x 300 parcel (SL1, SL2, SE1,
/// SW1, SWE1, FF1): the angle is the line's turn from square to its
/// frontage (0 for a line at 90 degrees, pi/6 for one at 60, -0.588 for a
/// swing line about (50, 300) meeting the frontage at (250, 0)); the
/// index is 1, 2, … for slide and free form lines and 4 for a swing line.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LotLineAttachment {
    /// The record's id.
    pub id: i32,
    /// The line's edge id in the container.
    pub edge: i32,
    pub angle: f64,
    pub key: i32,
    /// The key entry's index and its 17 unnamed bits (carried so a
    /// re-encode is bit-exact).
    pub index: f64,
    pub key_bits: u32,
}

impl Topology {
    /// The boundary of `face`: its segments chained into loops, each a run
    /// of `(point, bulge)` with the bulge of the segment that starts there,
    /// turned so the face is on the left.
    /// Points of edge `index` in 3D: arcs tessellated, each segment's
    /// elevation interpolated between its two nodes.
    pub fn edge_points(&self, index: usize) -> Vec<Vector3> {
        let Some(edge) = self.edges.get(index) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for w in edge.windows(2) {
            let (a, b) = (w[0], w[1]);
            let points = segment_points(a.point, b.point, a.bulge);
            let n = points.len() as f64;
            out.extend(points.iter().enumerate().map(|(i, p)| Vector3::new(p.x, p.y, a.z + (b.z - a.z) * i as f64 / n)));
        }
        out.extend(edge.last().map(|v| Vector3::new(v.point.x, v.point.y, v.z)));
        out
    }

    pub fn face_boundary(&self, face: i32) -> Vec<Vec<(Vector2, f64)>> {
        // Segments with the face on the left (`a`) or right (`b`) side.
        let mut segments: Vec<(Vector2, Vector2, f64)> = Vec::new();
        for edge in &self.edges {
            for w in edge.windows(2) {
                let (v, next) = (w[0], w[1]);
                if v.faces.0 == face {
                    segments.push((v.point, next.point, v.bulge));
                } else if v.faces.1 == face {
                    segments.push((next.point, v.point, -v.bulge));
                }
            }
        }
        let near = |a: Vector2, b: Vector2| a.distance(&b) <= 1e-6 * (1.0 + a.x.abs().max(a.y.abs()));
        let mut loops = Vec::new();
        while let Some((a, b, bulge)) = segments.pop() {
            let mut run = vec![(a, bulge)];
            let mut tip = b;
            while let Some(i) = segments.iter().position(|s| near(s.0, tip)) {
                let (p, q, g) = segments.swap_remove(i);
                run.push((p, g));
                tip = q;
            }
            run.push((tip, 0.0));
            loops.push(run);
        }
        loops
    }
}

impl Topology {
    /// The boundary loops of `face` as points, arcs divided.
    pub fn face_polylines(&self, face: i32) -> Vec<Vec<Vector2>> {
        self.face_boundary(face)
            .into_iter()
            .map(|run| {
                let mut points: Vec<Vector2> = run.windows(2).flat_map(|w| segment_points(w[0].0, w[1].0, w[0].1)).collect();
                points.extend(run.last().map(|p| p.0));
                points
            })
            .collect()
    }
}

fn node_list(data: &[u8], pos: usize, end: usize) -> Option<(Vec<(i32, Vector2, f64)>, usize, i32)> {
    let mut bits = Bits::new(data, pos, end);
    let next_free = bits.bit_long()?;
    let n = bits.bit_long()?;
    let mut id = bits.bit_long()?;
    // A container whose members were moved onto the site holds no nodes
    // (first id 0) until the application builds it again (WT04 to WT06,
    // WP01, WP02).
    if n == 0 && id == 0 && (1..=1_000_000).contains(&next_free) {
        return Some((Vec::new(), bits.pos, next_free));
    }
    if !(1..=100_000).contains(&n) || next_free > 1_000_000 || n >= next_free || id < 1 || id >= next_free {
        return None;
    }
    let mut nodes: Vec<(i32, Vector2, f64)> = Vec::with_capacity(n as usize);
    for i in 0..n {
        let (x, y, z) = (bits.bit_double()?, bits.bit_double()?, bits.bit_double()?);
        if ![x, y, z].iter().all(|v| v.is_finite() && v.abs() < 1e12) {
            return None;
        }
        match bits.bits_value(3)? {
            0b010 => {}
            // The extended node stores an additional raw double before the next node ID.
            0b000 => {
                bits.raw_double()?.is_finite().then_some(())?;
            }
            _ => return None,
        }
        let next = bits.bit_long()?;
        let last = i + 1 == n;
        if last != (next == 0) || (!last && !(1..next_free).contains(&next)) || nodes.iter().any(|m| m.0 == id) {
            return None;
        }
        nodes.push((id, Vector2::new(x, y), z));
        id = next;
    }
    Some((nodes, bits.pos, next_free))
}

/// The edge area at `pos`: its two head words, then the slots.
///
/// The head words come in three recorded forms, named by the words'
/// relation (the #732 count-form family, one relation each — so every
/// head admits exactly one form and no second parse is ever tried):
///
/// - the standard `(next free edge id, slots)` of the parcel-site and
///   grading corpora, where every observed record keeps slots < next free
///   (the empty form `(1, 0)` included), and an edge's id must fall below
///   the next free id;
/// - the corridor-target site containers' count-form `(count, count)`
///   (the 2026-11-28 corridor-site live-capture pair, Corridor-2a
///   before/after a feature line joined its site — md5 2946fc0e… /
///   75df0030…): both words are the occupied slot count and count up
///   together on a member add (`BL 1, BL 1` with one edge of id 3;
///   `BL 2, BL 2` with edge ids 1 and 3 after a second feature line
///   joined) — word1 is no id bound there (the recorded ids exceed it),
///   so the id check for the form is a positive-id sanity bound only;
/// - the corridor-target containers' slots-above form `(1, slots)`: the
///   second word above the first (the container-unknowns inventory's
///   2026-12-01 corpus census: 39 records over 23 tutorial drawings —
///   Assembly-2a/b/c, Corridor-2a..5c, Earthworks-1/2, Mass Haul-1/2,
///   Part Builder-3a/b, Plan Production-Section Sheets, Sections-* —
///   `(BL 1, BL 3)` on 37 and `(BL 1, BL 2)` on 2, every slot occupied,
///   edge ids 1–7 above the head word, the bodies walking clean under the
///   standard slot grammar into the shared closing section). Word1 is no
///   id bound here either (the recorded ids exceed it), so the id check
///   is the same positive-id sanity bound; and as on the count-form the
///   second word counts the occupied slots — every recorded container
///   fills each slot it lists — so a free-slot `2` would contradict the
///   head and refuses.
///
/// Which form a record carries is deterministic from its own bytes, and
/// the forms falsify each other: the words' relation (<, =, >) names
/// exactly one form — a count-form or slots-above head read as standard
/// hits slots at or above next free, and a standard head fails both
/// other forms' relations (every standard record of the census —
/// 274 x (2, 1), (4, 1), (8, 7), (13, 12), (34, 33), (103, 102),
/// (170, 78/80/82), (260, 157), (90, 1), (25, 13), (4, 3), (3, 2),
/// (12, 4), (34, 21), (37, 27), (38, 1), (40, 2), (57, 52), (259, 231) —
/// keeps its second word below its first). No record
/// satisfies two rules, so the branch is total and no second parse is
/// ever tried; the slots themselves decode by the shared grammar.
#[expect(clippy::type_complexity, reason = "a tuple of results that its callers destructure at once")]
fn edges(data: &[u8], pos: usize, end: usize, nodes: &[(i32, Vector2, f64)]) -> Option<(Vec<Vec<TopologyVertex>>, Vec<i32>, Vec<i32>, usize, Vec<usize>, Vec<[Vec<i32>; 4]>)> {
    let mut bits = Bits::new(data, pos, end);
    let first = bits.bit_long()?;
    let slots = bits.bit_long()?;
    // The words' relation names the form: standard below, count-form
    // equal, the corridor-target slots-above form above.
    let count_form = slots == first;
    let slots_above = slots > first;
    if !(0..=10_000).contains(&slots) {
        return None;
    }
    let mut out = Vec::new();
    let mut all_flags = Vec::new();
    let mut ids = Vec::new();
    let mut vacant = Vec::new();
    let mut lists = Vec::new();
    for slot in 0..slots {
        // A member that left keeps its slot as a lone 2.
        match bits.bit_long()? {
            2 if count_form || slots_above => return None,
            2 => {
                vacant.push(slot as usize);
                continue;
            }
            0 => {}
            _ => return None,
        }
        // The slot's edge ID: its slot number in a container Civil 3D wrote
        // in one go, any free ID once members moved between containers —
        // and, on the corridor-target forms (count and slots-above), free
        // of the head word (recorded ids 3 under a head of 1, 5–7 under a
        // head of 1): a positive-id sanity bound only.
        let id = bits.bit_long()?;
        let valid_id = if count_form || slots_above {
            (1..=1_000_000).contains(&id)
        } else {
            (1..first).contains(&id)
        };
        valid_id.then_some(())?;
        let (run, edge_flags, closing) = edge_body(&mut bits, nodes)?;
        lists.push(closing);
        out.push(run);
        all_flags.push(edge_flags);
        ids.push(id);
    }
    Some((out, all_flags, ids, bits.pos, vacant, lists))
}

/// An edge's body after its slot tag and id: flags, the vertex run (a
/// closed edge ends with a copy of its first vertex), the edge's
/// elevation-point keys and the three closing lists.
fn edge_body(bits: &mut Bits<'_>, nodes: &[(i32, Vector2, f64)]) -> Option<(Vec<TopologyVertex>, i32, [Vec<i32>; 4])> {
    // Edge flags: bit 1 marks a closed edge (a lot line around a
    // parcel), whose last vertex starts the segment back to the first.
    let edge_flags = bits.bit_long()?;
    let closed = edge_flags & 1 != 0;
    // An edge can be left with no vertices; it keeps its place.
    let n = bits.bit_long()?;
    if !(0..=100_000).contains(&n) || bits.bit_long()? != 0 {
        return None;
    }
    let mut run = Vec::with_capacity(n as usize);
    for i in 0..n {
        let kind = bits.bit_long()?;
        let flags = bits.bit_long()?;
        let node = bits.bit_long()?;
        let faces = (bits.bit_long()?, bits.bit_long()?);
        // The last vertex ends the edge (2), or on a closed edge starts
        // the segment (0) or arc (1, a circle) back to the first one.
        let last = i + 1 == n;
        if !(0..=2).contains(&kind) || (!last && kind == 2) || (last && kind == 0 && !closed) {
            return None;
        }
        let bulge = if kind == 1 {
            let b = bits.bit_double().filter(|b| b.is_finite())?;
            (bits.bit_long()? == 0).then_some(b)?
        } else {
            0.0
        };
        let &(_, point, z) = nodes.iter().find(|m| m.0 == node)?;
        run.push(TopologyVertex { point, z, flags, faces, bulge, node, key: 0 });
    }
    // A closed edge ends with a copy of its first vertex.
    if run.last().is_some_and(|v| v.bulge != 0.0 || v.faces != (0, 0)) {
        let first = run[0];
        run.push(TopologyVertex { bulge: 0.0, faces: (0, 0), ..first });
    }
    // A list after the vertices (empty on alignments; one entry once a
    // feature line has an elevation point), then three more lists.
    let listed = bits.bit_long()?;
    if !(0..=100_000).contains(&listed) {
        return None;
    }
    // The keys of the edge's elevation points, in edge order (on a
    // graded site its gradings' table keys too: bg2's graded line lists
    // `1, 5, 6, 2`, none its own point's).
    let mut closing: [Vec<i32>; 4] = Default::default();
    let mut points = run.iter_mut().filter(|v| v.is_elevation_point());
    for _ in 0..listed {
        let key = bits.bit_long()?;
        closing[0].push(key);
        if let Some(v) = points.next() {
            v.key = key;
        }
    }
    // Three lists `BL n, n x BL`, empty on alignments and in the
    // containers this crate writes; in a graded site's graph they name
    // other edges (Grading-3A: `(), (22), ()`; Grading-4: `(2), (), ()`
    // and `(), (1, 3), ()`).
    for list in &mut closing[1..] {
        let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 2 <= bits.remaining())?;
        for _ in 0..n {
            list.push(bits.bit_long()?);
        }
    }
    Some((run, edge_flags, closing))
}

/// The face list at `pos`: `BL next free id, BL count, per face {BL id,
/// BL id, BL flags, BL loops, per loop {BL entry node, BL entry index}}`;
/// the ids in list order, the outside face's (id 1) flags and entries, and
/// the position after the list.
#[expect(clippy::type_complexity, reason = "a tuple of results that its callers destructure at once")]
fn face_list(
    data: &[u8],
    pos: usize,
    end: usize,
) -> Option<(Vec<i32>, Vec<i32>, i32, Vec<(i32, i32)>, usize, Vec<Vec<(i32, i32)>>)> {
    let mut bits = Bits::new(data, pos, end);
    bits.bit_long()?;
    let count = bits.bit_long()?;
    (0..=100_000).contains(&count).then_some(())?;
    let (mut ids, mut flags, mut outside, mut entries, mut all) = (Vec::new(), Vec::new(), 0, Vec::new(), Vec::new());
    for _ in 0..count {
        let id = bits.bit_long()?;
        bits.bit_long()?;
        let face_flags = bits.bit_long()?;
        let loops = bits.bit_long()?;
        (0..=100_000).contains(&loops).then_some(())?;
        let mut these = Vec::new();
        for _ in 0..loops {
            let entry = (bits.bit_long()?, bits.bit_long()?);
            if id == 1 {
                entries.push(entry);
            }
            these.push(entry);
        }
        all.push(these);
        if id == 1 {
            outside = face_flags;
        }
        ids.push(id);
        flags.push(face_flags);
    }
    Some((ids, flags, outside, entries, bits.pos, all))
}

/// A graph's nodes, edges and faces at `pos`; the position after the
/// faces.
fn graph_end(data: &[u8], pos: usize, end: usize) -> Option<usize> {
    let (nodes, after, _) = node_list(data, pos, end)?;
    let (_, _, _, faces, _, _) = edges(data, after, end, &nodes)?;
    face_list(data, faces, end).map(|f| f.4)
}

/// The elements a container keeps between its elevation-point table and
/// its graph: `BL next free id, BL n`, then `n` elements (see
/// [`element`]); the position after them. A site without gradings and an
/// alignment companion keep none (`BL 1, BL 0`). A graded site keeps
/// groups and faces (Grading-4: 3 elements; Grading-7: 11, the
/// application's ids 6 to 16), in no particular order.
///
/// A parcel-site container keeps interaction records (kind 0) instead —
/// the application's record of how the site's lot lines meet, whose
/// frames are unmapped (Labels-Parcels `Site`: 25, Parcel-2C
/// `Subdivision A`: 18, Parcel-1C: 4, Parcel-1D: 16, Parcel-2A/2B: 18
/// each; no modeler stream in any of them). They refuse here, and the
/// site graph they replace does not exist in the record: the
/// `BL 0x80000001` gate word never occurs in those six containers, so
/// the topology reads `None` with the table decoded (see
/// `elevation_keys`). The parcel-site containers that DO carry the
/// standard graph (Parcel-1B: 13 edges, Parcel-1E: 82, Parcel-3A: 80)
/// keep no elements and read through.
///
/// The interaction records themselves open
/// `BL id, BL 0, BL id, BL word`: `id` is the record's lot line (the
/// graph containers' edge id space, in the same slot order), and `word`
/// is unnamed — a data-stream word, not a handle; Parcel-2C's records
/// carry 0x304, 0x305, 0x314 and 0x315 (0x304 with bits 0x01 and 0x10 in
/// every combination, so likely flags). After the prefix the record carries a
/// `0xC0DE0127` marker word and its raw (prefix-less) coordinate
/// doubles; the tail is unmapped, so a kind-0 record still refuses here.
fn elements(data: &[u8], pos: usize, end: usize) -> Option<usize> {
    let mut bits = Bits::new(data, pos, end);
    bits.bit_long()?;
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 2 <= bits.remaining())?;
    let mut pos = bits.pos;
    for _ in 0..n {
        pos = element(data, pos, end)?;
    }
    Some(pos)
}

/// One element:
///
/// ```text
/// BL id, BL kind (1 a face, 2 a group, 5 two edges' crossing: its
///   head's word and BD, then 4 x BL, see [`element_inner`]; 0 a parcel-site interaction
///   record — it opens `BL id, BL word` with the word unnamed; its tail
///   is unmapped, it refuses),
/// BL id, BL flags, BD, 6 x BL,
/// BL (a group: the id of one of its faces),
/// a face: B 0, B 0, BS 2, the face's body (a modeler binary stream,
///   read to its end record), BL 3, BL 0, BL 0, BL 1, BL 0, the face's
///   own elements and graph (`BL 1, BL 0` and an empty graph in the
///   samples, or nodes and edges), BL 0, BL parent (the group's id),
///   BL previous face, BL next face (0: none), BD, BD
/// ```
///
/// Proved on the six graded tutorial containers (Grading-3A to Grading-8):
/// each walks its count of elements and ends exactly at the site graph's
/// `BL 0x80000001`, and the site graph that follows holds the site's
/// feature lines (Grading-7: edges of 90, 19 and 17 vertices, as the
/// application reports for its three feature lines).
///
/// A slot whose element was removed holds `BL 0, BL 4` and still counts
/// toward the list's count (measured: a pad graded on four sides, then
/// edited, lists 16 slots, ids 3, 13 and 14 vacant; with the three
/// vacant slots read the walk ends at the site graph's gate word).
// ponytail: the flags, the BD, the six BLs and the two closing BDs are
// read past unnamed; name them from a drawing that varies one grading
// property at a time.
pub(super) fn element(data: &[u8], pos: usize, end: usize) -> Option<usize> {
    element_inner(data, pos, end).map(|(next, _, _)| next)
}

/// What an element of a site container's list says of itself: its id and
/// kind (1 a face, 2 a group), its word, the seven words of its head, and,
/// for a face, the id of the group it belongs to.
///
/// Measured on a pad graded on four sides and on the tutorial's Grading-8:
/// a grading's face lists the site edges it was built from in its head's
/// words 2 to 5: its daylight line, its footprint, and the projection
/// lines at its start and at its end (0: none). A group whose word is
/// `0x100` is not a grading's (Grading-8's two such groups match no
/// grading); the others are the gradings, in list order (see
/// [`GradingFace`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElementHead {
    pub id: i32,
    pub kind: i32,
    pub word: i32,
    pub words: [i32; 7],
    pub parent: i32,
}

/// [`element`] with the element's modeler body's span: the position after
/// the element and, when the element is a face with a modeler stream, the
/// body's start bit and its byte length (the stream the SAB reader
/// consumed, through its end marker).
fn element_inner(data: &[u8], pos: usize, end: usize) -> Option<(usize, Option<(usize, usize)>, Option<ElementHead>)> {
    let mut bits = Bits::new(data, pos, end);
    let id = bits.bit_long()?;
    let kind = bits.bit_long()?;
    if id == 0 && kind == 4 {
        // A vacant slot (see [`element`]).
        return Some((bits.pos, None, None));
    }
    (bits.bit_long()? == id).then_some(())?;
    let word = bits.bit_long()?;
    if kind == 0 && word == ATTACHED_LOT_LINE {
        // An attached lot line's record (see [`LotLineAttachment`]).
        let _angle = bits.bit_double()?;
        for want in [None, Some(0), None, Some(1)] {
            let v = bits.bit_long()?;
            want.is_none_or(|w| w == v).then_some(())?;
        }
        return Some((bits.pos, None, None));
    }
    bits.bit_double()?;
    if kind == 5 {
        // Where two edges cross (a grading's daylight across another
        // edge): `BL 0, BL 0`, then the two edges' ids, one element for
        // each order (measured: 1 and 148, then 148 and 1, on four sites
        // whose daylight crosses a pad's edge once, twice and at its
        // corner).
        // ponytail: the word (0x300) and the two zeros are read past
        // unnamed.
        for _ in 0..4 {
            bits.bit_long()?;
        }
        return Some((bits.pos, None, None));
    }
    let mut words = [0; 7];
    for w in &mut words {
        *w = bits.bit_long()?;
    }
    let mut head = ElementHead { id, kind, word, words, parent: 0 };
    match kind {
        2 => return Some((bits.pos, None, Some(head))),
        1 => {}
        _ => return None,
    }
    // A first bit set: a face with no modeler body (measured: the faces
    // beside a daylight crossing another edge, which also lists the
    // crossing's elements, kind 5).
    let solid = match bits.bit()? {
        true => None,
        false => {
            (!bits.bit()? && bits.bit_short()? == 2).then_some(())?;
            let body: Vec<u8> = {
                let mut copy = Bits::new(data, bits.pos, end);
                (0..copy.remaining() / 8).map(|_| copy.raw_short_byte()).collect::<Option<_>>()?
            };
            let body_at = bits.pos;
            let (_, used) = SabReader::read_with_consumed(&body).ok()?;
            bits.skip(used.checked_mul(8)?)?;
            Some((body_at, used))
        }
    };
    for want in [3, 0, 0, 1, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    let mut bits = Bits::new(data, elements(data, bits.pos, end)?, end);
    (bits.bit_long()? as u32 == 0x8000_0001).then_some(())?;
    let mut bits = Bits::new(data, graph_end(data, bits.pos, end)?, end);
    (bits.bit_long()? == 0).then_some(())?;
    head.parent = bits.bit_long()?;
    for _ in 0..2 {
        bits.bit_long()?;
    }
    bits.bit_double()?;
    bits.bit_double()?;
    Some((bits.pos, solid, Some(head)))
}

/// How many edges and faces the own graph of the face element at `pos`
/// lists. `None` for another element, or a graph with a vacant edge slot
/// (whose references are not measured).
pub(super) fn face_graph_size(data: &[u8], pos: usize, end: usize) -> Option<(usize, usize)> {
    let (body, used) = element_inner(data, pos, end)?.1?;
    let mut bits = Bits::new(data, body + used * 8, end);
    // `BL 3, BL 0, BL 0, BL 1, BL 0` before the elements, the gate after
    // them (both checked by the walk above).
    for _ in 0..5 {
        bits.bit_long()?;
    }
    let mut bits = Bits::new(data, elements(data, bits.pos, end)?, end);
    bits.bit_long()?;
    let (nodes, after, _) = node_list(data, bits.pos, end)?;
    let (edges, _, _, faces, vacant, _) = edges(data, after, end, &nodes)?;
    vacant.is_empty().then_some(())?;
    Some((edges.len(), face_list(data, faces, end)?.0.len()))
}

/// The span of a container's elevation-point table and element list in
/// its main stream: from the table's next free key to the site graph's
/// gate word.
pub(super) fn element_span(data: &[u8], start: usize, end: usize) -> Option<(usize, usize)> {
    let t = elevation_keys(data, start, end)?;
    Some((t.at, elements(data, t.after, end)?))
}

/// The heads of a container's elements, in list order (vacant slots and
/// attached lot lines left out). `None` when the list refuses.
pub(super) fn element_heads(data: &[u8], start: usize, end: usize) -> Option<Vec<ElementHead>> {
    let table = elevation_keys(data, start, end)?;
    let mut bits = Bits::new(data, table.after, end);
    bits.bit_long()?;
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 2 <= bits.remaining())?;
    let mut pos = bits.pos;
    let mut out = Vec::new();
    for _ in 0..n {
        let (next, _, head) = element_inner(data, pos, end)?;
        out.extend(head);
        pos = next;
    }
    Some(out)
}

/// The modeler streams of a container's face elements, as raw bytes: one
/// per element that carries a modeler stream, in element order, each
/// through its end marker's tagged word (the constant the typed codec
/// verifies; the element's frame words read from those same bits, so the
/// walk's own skip count is unaffected, see [`element_inner`]). The bytes
/// the documents in [`element_solids`] are parsed from — the typed
/// `ASM BinaryFile4` codec's round-trip proof reads these (see
/// `tests/asm_sab_emit.rs`, the env-gated corpus comparison).
pub(super) fn element_solid_streams(
    data: &[u8],
    start: usize,
    end: usize,
) -> Option<Vec<Vec<u8>>> {
    let table = elevation_keys(data, start, end)?;
    let mut bits = Bits::new(data, table.after, end);
    bits.bit_long()?;
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 2 <= bits.remaining())?;
    let mut streams = Vec::new();
    for _ in 0..n {
        let (pos, body, _) = element_inner(data, bits.pos, end)?;
        bits = Bits::new(data, pos, end);
        let Some((at, len)) = body else { continue };
        let mut stream = Bits::new(data, at, end);
        let mut bytes: Vec<u8> =
            (0..len).map(|_| stream.raw_short_byte()).collect::<Option<_>>()?;
        // The end marker's tagged word, past the classic reader's measure.
        let mut tail = Bits::new(data, at + len * 8, end);
        if let Some(tag) = tail.raw_short_byte() {
            if tag == crate::entities::acis::sab::ASM4_END_TAG {
                bytes.push(tag);
                for _ in 0..4 {
                    bytes.push(tail.raw_short_byte()?);
                }
            }
        }
        streams.push(bytes);
    }
    Some(streams)
}

/// The modeler bodies of a container's elements: one parsed SAB document
/// per face element that carries a modeler stream, in element order. The
/// streams are `ASM BinaryFile4` — Autodesk ShapeManager's SAB (Standard
/// ACIS Binary) payload, the publicly documented tag grammar (tag bytes
/// 0x02 char through 0x17 int64, 0x0d/0x0e identifier lineage,
/// 0x0f/0x10 subtype open/close, 0x11 record terminator) — and the
/// crate's regular [`SabReader`] parses them; this walk only finds where
/// they sit. A graded site's elements carry the gradings' solution
/// solids, one ACIS body per stream: on the six tutorial graded sites
/// the 22 streams parse to the last record, every reference resolves
/// (37,892 across the set, none dangling), each body reaches every
/// record of its stream, and the points are the solutions' world-space
/// drawing coordinates (see
/// `tests/civil_grading_sab_streams.rs`). Elements without a stream (the
/// groups) contribute nothing.
///
/// The frame around each stream is the graded container's own (see
/// [`element`]): a stream is read only where an element's frame says one
/// sits, never scanned for, and a stream that does not parse to its end
/// marker refuses the whole walk.
///
/// What this is not: a B-rep model. The documents carry the raw record
/// chain — entity types, topology pointers, geometry values — for
/// consumers to interpret; naming the solids' semantics (the criteria
/// they solve, the surfaces' engineering meaning) is a follow-up.
pub(super) fn element_solids(data: &[u8], start: usize, end: usize) -> Option<Vec<SatDocument>> {
    element_solid_streams(data, start, end)?
        .iter()
        .map(|bytes| SabReader::read(bytes).ok())
        .collect()
}

/// The elevation-point table a site container or alignment companion
/// records after the shared class head (see [`elevation_keys`]).
#[derive(Debug, Clone, PartialEq, Default)]
struct ElevationKeys {
    /// The bit position of the table's next free key.
    at: usize,
    /// The table's next free key.
    next_key: i32,
    /// The elevation points: `(key, the point's vertex index in its
    /// feature line, form)`, in table order.
    points: Vec<(i32, i32, i32)>,
    /// The number of form-25 markers (see [`elevation_keys`]); they carry
    /// no point.
    markers: usize,
    /// The bit position after the table's last counted entry.
    after: usize,
    /// The form-15 entries (attached lot lines): key, index, 17 bits.
    attached: Vec<(i32, f64, u32)>,
}

/// The elevation-point table of a site container or alignment companion
/// body: the next free key, each point's key and vertex index, and the
/// position after the table. A point the container records in the form
/// `k2` 21 keeps its elevation in the table; one in the forms `k2` 22,
/// 24 or 15 stores none here — the key and its point's index only, the
/// elevation living elsewhere in the record (in the nodes of the section
/// that follows the table on a container the application extended; the
/// forms' frames are layout-identical, the form word the only
/// difference — 8/8 verified across the tutorial grading containers, and
/// form 15 on the parcel-site containers: Labels-Parcels `Site` 0x4676
/// (13 entries), Parcel-2C `Subdivision A` 0xC38 (9), and the
/// Parcel-1C/1D/2A/2B sites (2/8/9/9), the parcel-site form word the
/// only difference from 22/24 — 41/41 entries). A grading container also
/// carries one form-25 marker: a field-less entry `BL key, BL 25` (12
/// bits, key 0) with no point. The walk stops exactly at the head's
/// count — what follows is not table grammar (the elements, see
/// [`elements`]). `None` when the head or the table does not follow the
/// layout.
///
/// ```text
/// BS 0x04BE, BL key (0 for a site container, 0x80000000 | n for a
/// companion), BL 0, BL 0, [BL 0, B 1, RC n, n x key,] BL 32,
/// 7 bits 0111010,
/// BL next free key, BL k, k x { BL key,
///   21: BD the point's index in its feature line, 17 bits, BL key,
///       BL 0, BL 0, BD elevation, B 0, BL 0,
///   22, 24 or 15: the same frame without the elevation,
///   25: nothing }
/// ```
///
/// The bracketed keys (the shared key grammar, `alignment::key`) are
/// written on companions only: one key, 0x0300D012 with byte 1, in all
/// 68 such records of the samples (8 with a non-empty topology: the
/// alignments the application made for corridor feature-line baselines,
/// and E-K4's companion once the application rebuilt that corridor).
/// The rest of the record is the plain form's bit for bit (KA07 "DCE"
/// against the same companion in E-K4-rb).
fn elevation_keys(data: &[u8], start: usize, end: usize) -> Option<ElevationKeys> {
    let mut bits = Bits::new(data, start, end);
    (bits.bit_short()? == 0x04BE).then_some(())?;
    bits.bit_long()?;
    for _ in 0..2 {
        (bits.bit_long()? == 0).then_some(())?;
    }
    match bits.bit_long()? {
        32 => {}
        // The keyed form: `BL 0, B 1, RC n, n x key, BL 32`.
        0 => {
            bits.bit()?.then_some(())?;
            for _ in 0..bits.bits_value(8)? {
                super::alignment::key(&mut bits)?;
            }
            (bits.bit_long()? == 32).then_some(())?;
        }
        _ => return None,
    }
    bits.skip(7)?;
    let at = bits.pos;
    let next_key = bits.bit_long()?;
    let count = bits.bit_long()?;
    (0..=100_000).contains(&count).then_some(())?;
    let mut table = ElevationKeys { at, next_key, ..Default::default() };
    for _ in 0..count {
        let key = bits.bit_long()?;
        let form = bits.bit_long()?;
        if form == 25 {
            // A marker, not a point: no index, no flags, no second key.
            (key == 0).then_some(())?;
            table.markers += 1;
            continue;
        }
        let index = bits.bit_double()?;
        if !(index.is_finite() && index >= 0.0 && index < 100_000.0 && index.fract() == 0.0) {
            return None;
        }
        let mut raw = 0_u32;
        for _ in 0..17 {
            raw = raw << 1 | bits.bit()? as u32;
        }
        (bits.bit_long()? == key).then_some(())?;
        (bits.bit_long()? == 0).then_some(())?;
        (bits.bit_long()? == 0).then_some(())?;
        if form == 21 {
            bits.bit_double()?;
            bits.bit()?;
            bits.bit_long()?;
        } else if form != 22 && form != 24 && form != 15 {
            return None;
        }
        if form == 15 {
            table.attached.push((key, index, raw));
        }
        table.points.push((key, index as i32, form));
    }
    table.after = bits.pos;
    Some(table)
}

/// The feature-style collection a drawing's root `AECC_FEATURE_STYLE`
/// record lists: each child's handle and GUID text, with the header's
/// reference words (see [`style_root`]).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FeatureStyleRoot {
    /// Each child's handle, in the record's list order.
    pub children: Vec<u64>,
    /// Each child's GUID (32 hex digits), in the same order.
    pub guids: Vec<String>,
    /// The header's reference word per child: the child's key in the
    /// collection with the vendor records' 0x80000000 flag. The values
    /// are the application's, unnamed beyond the flag — carried so a
    /// re-encode is bit-exact.
    pub reference_words: Vec<i32>,
}

/// The feature-style root form of an `AECC_FEATURE_STYLE` record: the
/// drawing's feature-line style collection — one per drawing, owned by
/// the style tree's feature-styles node, listing the drawing's
/// feature-line styles. The site containers share the class but not the
/// form: their head lists no children and their body holds the site's
/// topology, where the root's is the container's empty form. 161 corpus
/// records (one per drawing, 117 to 3597 bytes; the 2026-12-01
/// container-unknowns inventory's U-3, whose recorded opener
/// `BL 240, BL 0xA2E000C8` was the 40-bit record header read a class
/// word too early — the body opens `BS 0x04BE` like every form of the
/// class).
///
/// ```text
/// BS 0x04BE, BL 30 (the collection's own key, the style tree's
///                 default-style id),
/// BL n, n x BL    a reference word per child: the child's key in the
///                 collection with the vendor records' 0x80000000 flag
///                 (413 corpus words, every one flagged; the crate's own
///                 style collections write the keys plain). Carried, not
///                 interpreted: the writer ([`crate::classes::civil::
///                 write_feature_style_root`]) writes them back as read.
/// BL 0            the style head's second list: empty (see `style`).
/// BL 32, 7 bits 0111010           the container head's gate and flags.
/// BL 1, BL 0      the elevation-point table: next free key 1, no points.
/// BL 1, BL 0      the elements: next free id 1, none.
/// BL 0x80000001   the site graph's gate.
/// nodes: BL 1, BL 0, BL 0        next free id 1, none (the form of a
///                 container whose members left, [`node_list`]).
/// edges: BL 1, BL 0              next free id 1, no slots ([`edges`]).
/// faces: BL 2, BL 0              next free id 2, none ([`face_list`]).
/// BL 0, 3 x { BL 1, BL 100 }, 6 x BL 1, 6 x BL 0
///                 the closing section's empty-collection form (134
///                 bits, identical in all 161 corpus records; the
///                 alignment companions' variant pairs `BL 1, BL 100`
///                 six times instead of three).
/// ```
///
/// The record's text stream keeps each child's GUID (32 hex digits)
/// after the record's own empty text, and its references the children's
/// handles; a child style is an `AECC_FEATURE_STYLE` record owned by the
/// root (see `ToolsetObject::feature_style_root`). Returns the reference
/// words, one per child; `None` when the bytes are not the form — a
/// site container or companion refuses here (its head lists no
/// children, its table holds points or its graph edges).
pub(super) fn style_root(data: &[u8], start: usize, end: usize) -> Option<Vec<i32>> {
    let mut bits = Bits::new(data, start, end);
    (bits.bit_short()? == 0x04BE).then_some(())?;
    (bits.bit_long()? == 30).then_some(())?;
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining() / 2)?;
    let mut words = Vec::with_capacity(n);
    for _ in 0..n {
        words.push(bits.bit_long()?);
    }
    (bits.bit_long()? == 0).then_some(())?;
    (bits.bit_long()? == 32).then_some(())?;
    for flag in [0, 1, 1, 1, 0, 1, 0] {
        (bits.bits_value(1)? == flag).then_some(())?;
    }
    // The empty container body: a table with no points, no elements, the
    // gate, and no graph — the shared readers walk it, the counts pin it.
    let table = (bits.bit_long()?, bits.bit_long()?);
    (table == (1, 0)).then_some(())?;
    let elements = (bits.bit_long()?, bits.bit_long()?);
    (elements == (1, 0)).then_some(())?;
    (bits.bit_long()? as u32 == 0x8000_0001).then_some(())?;
    let (nodes, after, _) = node_list(data, bits.pos, end)?;
    nodes.is_empty().then_some(())?;
    let (edges, _, _, faces_at, _, _) = edges(data, after, end, &nodes)?;
    edges.is_empty().then_some(())?;
    let (faces, _, _, _, after, _) = face_list(data, faces_at, end)?;
    faces.is_empty().then_some(())?;
    // The closing section in the empty-collection form, then the main
    // stream's end.
    let mut bits = Bits::new(data, after, end);
    (bits.bit_long()? == 0).then_some(())?;
    for _ in 0..3 {
        let pair = (bits.bit_long()?, bits.bit_long()?);
        (pair == (1, 100)).then_some(())?;
    }
    for _ in 0..6 {
        (bits.bit_long()? == 1).then_some(())?;
    }
    for _ in 0..6 {
        (bits.bit_long()? == 0).then_some(())?;
    }
    (bits.pos == end).then_some(())?;
    Some(words)
}

/// ```text
/// BS 0x04BE, BL key (0 for a site container, 0x80000000 | n for a
/// companion), BL 0, BL 0, [keys,] BL 32, 7 bits 0111010,
/// elevation points (see [`elevation_keys`]), elements (see
/// [`elements`]; `BL 1, BL 0` without gradings), BL 0x80000001, node
/// list, edge list
/// ```
pub(super) fn topology(data: &[u8], start: usize, end: usize) -> Option<Topology> {
    topology_of(data, start, end, false)
}

/// [`topology`] for drawing only: when an element does not read (a form
/// not mapped yet), the graph is found again at the first `BL 0x80000001`
/// past the elements read whose node and edge lists read, so the site's
/// feature lines still draw. The elements past it and the lot line
/// attachments are not read: nothing may be written from this topology.
// ponytail: the gate word is searched bit by bit; map the element's form
// instead once it is measured.
pub(super) fn drawn_topology(data: &[u8], start: usize, end: usize) -> Option<Topology> {
    topology_of(data, start, end, true)
}

fn topology_of(data: &[u8], start: usize, end: usize, past_unread: bool) -> Option<Topology> {
    let read = |pos: usize, next_key: i32| -> Option<Topology> {
        let (nodes, after, next_node) = node_list(data, pos, end)?;
        let (edges, edge_flags, edge_ids, faces, vacant_slots, closing_lists) = edges(data, after, end, &nodes)?;
        (!edges.is_empty()).then_some(())?;
        let next_edge = Bits::new(data, after, end).bit_long()?;
        let next_face = Bits::new(data, faces, end).bit_long().unwrap_or(0);
        let (face_ids, face_flags, outside_face_flags, outside_entries, face_entries) =
            face_list(data, faces, end).map(|f| (f.0, f.1, f.2, f.3, f.5)).unwrap_or_default();
        Some(Topology { edges, edge_flags, edge_ids, face_ids, face_flags, next_node, next_key, outside_face_flags, outside_entries, face_entries, next_edge, next_face, vacant_slots, closing_lists, attachments: Vec::new(), attachment_next: 0 })
    };
    let t = elevation_keys(data, start, end)?;
    let gate = match elements(data, t.after, end) {
        Some(pos) => pos,
        None if past_unread => {
            let mut bits = Bits::new(data, t.after, end);
            bits.bit_long()?;
            let n = bits.bit_long()?;
            let mut pos = bits.pos;
            for _ in 0..n {
                match element(data, pos, end) {
                    Some(next) => pos = next,
                    None => break,
                }
            }
            // The last that reads: a face element keeps a graph of its own.
            let graph = (pos..end).rev().find_map(|at| {
                let mut bits = Bits::new(data, at, end);
                (bits.bit_long().is_some_and(|w| w as u32 == 0x8000_0001)).then_some(())?;
                read(bits.pos, t.next_key)
            });
            return graph;
        }
        None => return None,
    };
    let mut bits = Bits::new(data, gate, end);
    (bits.bit_long()? as u32 == 0x8000_0001).then_some(())?;
    let mut topology = read(bits.pos, t.next_key)?;
    let (next, records) = attachments(data, t.after, end)?;
    topology.attachment_next = next;
    for (id, angle, key, edge) in records {
        let &(_, index, key_bits) = t.attached.iter().find(|a| a.0 == key)?;
        topology.attachments.push(LotLineAttachment { id, edge, angle, key, index, key_bits });
    }
    Some(topology)
}

/// A site container's parcel numbering: the next manual and the next
/// automatic area counter, the two words after the count of styles that
/// opens the list after the faces (measured: a new site set to 5 and 7
/// writes `.., 7, 5`; a parcel then takes number 5 and the counter
/// moves to 6). Read from an empty container too.
pub(super) fn parcel_counters(data: &[u8], start: usize, end: usize) -> Option<(i32, i32)> {
    let t = elevation_keys(data, start, end)?;
    let mut bits = Bits::new(data, elements(data, t.after, end)?, end);
    (bits.bit_long()? as u32 == 0x8000_0001).then_some(())?;
    let mut b = Bits::new(data, graph_end(data, bits.pos, end)?, end);
    b.bit_long()?;
    Some((b.bit_long()?, b.bit_long()?))
}

/// The words of a site container the writer carries rather than derives:
/// the head's first word (0 on the sites this crate writes, 30 on the
/// site a drawing template brings: Corridor-5c's `Site`), the next free
/// node, edge, face and elevation-point key ids (read from a container
/// without members too: that `Site` lists none but keeps 19, 8, 2 and 1
/// from the members that left it), and the ten words after the parcel
/// counters (`1` ten times on the sites this crate writes, `1, 100` five
/// times on that `Site`).
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerFrame {
    pub head: i32,
    pub next_node: i32,
    pub next_edge: i32,
    pub next_face: i32,
    pub next_key: i32,
    pub counter_words: Vec<i32>,
}

pub(super) fn container_frame(data: &[u8], start: usize, end: usize) -> Option<ContainerFrame> {
    let mut head = Bits::new(data, start, end);
    (head.bit_short()? == 0x04BE).then_some(())?;
    let head = head.bit_long()?;
    let t = elevation_keys(data, start, end)?;
    let mut bits = Bits::new(data, elements(data, t.after, end)?, end);
    (bits.bit_long()? as u32 == 0x8000_0001).then_some(())?;
    let (nodes, after, next_node) = node_list(data, bits.pos, end)?;
    let next_edge = Bits::new(data, after, end).bit_long()?;
    let (_, _, _, faces, _, _) = edges(data, after, end, &nodes)?;
    let next_face = Bits::new(data, faces, end).bit_long()?;
    let mut b = Bits::new(data, face_list(data, faces, end)?.4, end);
    for _ in 0..3 {
        b.bit_long()?;
    }
    let counter_words = (0..10).map(|_| b.bit_long()).collect::<Option<Vec<_>>>()?;
    Some(ContainerFrame { head, next_node, next_edge, next_face, next_key: t.next_key, counter_words })
}

/// The element list's next free id and its attached lot line records
/// `(id, angle, key, edge)` (see [`LotLineAttachment`]).
fn attachments(data: &[u8], pos: usize, end: usize) -> Option<(i32, Vec<(i32, f64, i32, i32)>)> {
    let mut bits = Bits::new(data, pos, end);
    let next = bits.bit_long()?;
    let n = bits.bit_long()?;
    let mut pos = bits.pos;
    let mut out = Vec::new();
    for _ in 0..n {
        if let Some(record) = attachment(data, pos, end) {
            out.push(record);
        }
        pos = element(data, pos, end)?;
    }
    Some((next, out))
}

/// An attached lot line's record at `pos` (see [`LotLineAttachment`]).
fn attachment(data: &[u8], pos: usize, end: usize) -> Option<(i32, f64, i32, i32)> {
    let mut bits = Bits::new(data, pos, end);
    let id = bits.bit_long()?;
    (bits.bit_long()? == 0 && bits.bit_long()? == id && bits.bit_long()? == ATTACHED_LOT_LINE).then_some(())?;
    let angle = bits.bit_double()?;
    let key = bits.bit_long()?;
    bits.bit_long()?;
    let edge = bits.bit_long()?;
    Some((id, angle, key, edge))
}

/// The word of an attached lot line's record (see [`LotLineAttachment`]).
pub(crate) const ATTACHED_LOT_LINE: i32 = 0x305;

/// Test-only so the create modules' tests can build a root main stream
/// with the same frame.
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// MSB-first bit writer over a byte buffer, for building the app's
    /// recorded table forms bit for bit.
    struct W {
        bytes: Vec<u8>,
        n: usize,
    }

    impl W {
        fn new() -> Self {
            Self { bytes: vec![0; 4096], n: 0 }
        }
        fn bit(&mut self, b: u8) {
            if b != 0 {
                self.bytes[self.n / 8] |= 1 << (7 - self.n % 8);
            }
            self.n += 1;
        }
        fn raw(&mut self, bytes: &[u8]) {
            for &b in bytes {
                for i in (0..8).rev() {
                    self.bit((b >> i) & 1);
                }
            }
        }
        fn code(&mut self, c: u8) {
            self.bit((c >> 1) & 1);
            self.bit(c & 1);
        }
        fn bl(&mut self, v: i32) {
            match v {
                0 => self.code(2),
                1..=255 => {
                    self.code(1);
                    self.raw(&[v as u8]);
                }
                _ => {
                    self.code(0);
                    self.raw(&v.to_le_bytes());
                }
            }
        }
        fn bd(&mut self, v: f64) {
            if v == 0.0 {
                self.code(2);
            } else if v == 1.0 {
                self.code(1);
            } else {
                self.code(0);
                self.raw(&v.to_le_bytes());
            }
        }
        /// The shared class head and an elevation-point table: `entries`
        /// as `(key, form, index)` with the 17 bits between the index and
        /// the key, and the k2 21 entries carrying `668.0`.
        fn head_and_table(&mut self, entries: &[(i32, i32, f64)]) {
            self.code(0);
            self.raw(&0x04BEu16.to_le_bytes());
            self.bl(30);
            self.bl(0);
            self.bl(0);
            self.bl(32);
            for b in [0, 1, 1, 1, 0, 1, 0] {
                self.bit(b);
            }
            self.bl(33);
            self.bl(entries.len() as i32);
            for &(key, form, index) in entries {
                self.bl(key);
                self.bl(form);
                self.bd(index);
                for b in [1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 1, 0] {
                    self.bit(b);
                }
                self.bl(key);
                self.bl(0);
                self.bl(0);
                if form == 21 {
                    self.bd(668.0);
                    self.bit(0);
                    self.bl(0);
                }
            }
        }
        fn take(self) -> (Vec<u8>, usize) {
            (self.bytes[..(self.n + 7) / 8].to_vec(), self.n)
        }
    }

    #[test]
    fn site_nodes_read_the_extra_coordinate_before_the_next_id() {
        let mut w = W::new();
        w.bl(9); // next free id
        w.bl(3); // occupied nodes
        w.bl(4); // first node id
        for (point, flag, next) in [
            ([10., 20., 2.], 0b010, 7),
            ([11., 22., 3.], 0b000, 5),
            ([15., 23., 4.], 0b010, 0),
        ] {
            for coordinate in point {
                w.bd(coordinate);
            }
            for shift in (0..3).rev() {
                w.bit((flag >> shift) & 1);
            }
            if flag == 0b000 {
                w.raw(&8.75_f64.to_le_bytes());
            }
            w.bl(next);
        }
        let (data, end) = w.take();
        let (nodes, after, next_free) = node_list(&data, 0, end).expect("complete linked site node table");
        assert_eq!(after, end);
        assert_eq!(next_free, 9);
        assert_eq!(
            nodes,
            vec![
                (4, Vector2::new(10., 20.), 2.),
                (7, Vector2::new(11., 22.), 3.),
                (5, Vector2::new(15., 23.), 4.),
            ]
        );
    }

    /// The point forms the application writes: `k2` 21 with the elevation
    /// in the table (the form every observed container kept before an
    /// application extended it) and `k2` 22 without an elevation, as
    /// recorded bit for bit on the grading tutorial drawing (D008 capture,
    /// live-API-verified: keys 1, 3-12 with elevations and keys 20, 21,
    /// 27-32 without, each key's index its point's vertex index in its
    /// feature line).
    #[test]
    fn elevation_table_reads_both_point_forms() {
        let mut w = W::new();
        w.head_and_table(&[(8, 21, 1.0), (20, 22, 0.0)]);
        let (data, bits) = w.take();
        let table = elevation_keys(&data, 0, data.len() * 8).expect("the table reads");
        assert_eq!(table.next_key, 33);
        assert_eq!(table.points, vec![(8, 1, 21), (20, 0, 22)]);
        assert_eq!(table.markers, 0);
        // both entries are consumed: the position after the table is the
        // end of what was written
        assert_eq!(table.after, bits);
    }

    /// A table in another form refuses: the head path returns `None` and
    /// so does `topology`, instead of misreading the entries as the k2 21
    /// layout.
    #[test]
    fn elevation_table_refuses_another_form() {
        let mut w = W::new();
        w.head_and_table(&[(8, 21, 1.0), (20, 23, 0.0)]);
        let (data, _) = w.take();
        assert!(elevation_keys(&data, 0, data.len() * 8).is_none());
    }

    /// A container whose table holds a k2 22 entry feeds the head path:
    /// `topology` reads the first section after the table with the table's
    /// next key, exactly as for a k2 21-only table.
    #[test]
    fn topology_reads_the_first_section_after_a_k2_22_table() {
        let mut w = W::new();
        w.head_and_table(&[(8, 21, 1.0), (20, 22, 0.0)]);
        // BL 1, BL 0, marker, node list (next free 4, 2 nodes, 1 -> 2 -> end)
        w.bl(1);
        w.bl(0);
        w.bl(0x8000_0001u32 as i32);
        w.bl(4);
        w.bl(2);
        w.bl(1);
        for (x, y, z) in [(1.5, 2.5, 10.0), (4.5, 5.5, 12.0)] {
            w.bd(x);
            w.bd(y);
            w.bd(z);
            for b in [0, 1, 0] {
                w.bit(b);
            }
            w.bl(if x == 1.5 { 2 } else { 0 });
        }
        // edge list: next free 3, 1 slot: edge 1, flags, 2 vertices, an
        // empty key list, three zeros
        w.bl(3);
        w.bl(1);
        w.bl(0);
        w.bl(1);
        w.bl(0x1_0830);
        w.bl(2);
        w.bl(0);
        for (kind, flags, node, fa, fb) in [(0i32, 50i32, 1i32, 1i32, 1i32), (2, 2, 2, 0, 0)] {
            w.bl(kind);
            w.bl(flags);
            w.bl(node);
            w.bl(fa);
            w.bl(fb);
        }
        w.bl(0);
        w.bl(0);
        w.bl(0);
        w.bl(0);
        let (data, _) = w.take();
        let t = topology(&data, 0, data.len() * 8).expect("the first section reads");
        assert_eq!(t.edge_ids, vec![1]);
        assert_eq!(t.next_key, 33);
        assert_eq!(t.edges.len(), 1);
        assert_eq!(t.edges[0].iter().map(|v| (v.point.x, v.point.y, v.z)).collect::<Vec<_>>(), vec![(1.5, 2.5, 10.0), (4.5, 5.5, 12.0)]);
        assert_eq!(t.next_node, 4);
    }

    /// A companion in the keyed head form, as the application writes it
    /// (KA07-KA12 "E2B"/"E41", and E-K4 "DCE" once the application
    /// rebuilt the corridor; the rest of the record is the plain form's,
    /// bit for bit): `BL 0, B 1,
    /// RC 1`, the key 0x0300D012 with byte 1, then the plain form's
    /// `BL 32`. The topology reads; a third value other than 0 or 32
    /// does not.
    #[test]
    fn topology_reads_after_the_keyed_head() {
        let record = |third: i32| {
            let mut w = W::new();
            w.code(0);
            w.raw(&0x04BEu16.to_le_bytes());
            w.bl(0x8000_06AEu32 as i32);
            w.bl(0);
            w.bl(0);
            w.bl(third);
            if third == 0 {
                w.bit(1);
                w.raw(&[1]);
                w.bl(0x0300_D012);
                w.raw(&[1]);
                w.bl(32);
            }
            for b in [0, 1, 1, 1, 0, 1, 0] {
                w.bit(b);
            }
            // next free key 1, no elevation points, BL 1, BL 0, marker
            w.bl(1);
            w.bl(0);
            w.bl(1);
            w.bl(0);
            w.bl(0x8000_0001u32 as i32);
            // nodes: next free 3, two nodes 1 -> 2
            w.bl(3);
            w.bl(2);
            w.bl(1);
            for (x, next) in [(0.0, 2), (300.0, 0)] {
                w.bd(x);
                w.bd(-10.0);
                w.bd(0.0);
                for b in [0, 1, 0] {
                    w.bit(b);
                }
                w.bl(next);
            }
            // edges: next free 2, one slot: edge 1 from node 1 to node 2
            w.bl(2);
            w.bl(1);
            w.bl(0);
            w.bl(1);
            w.bl(0x30);
            w.bl(2);
            w.bl(0);
            for (kind, flags, node, fa, fb) in [(0, 2, 1, 1, 1), (2, 10, 2, 0, 0)] {
                w.bl(kind);
                w.bl(flags);
                w.bl(node);
                w.bl(fa);
                w.bl(fb);
            }
            for _ in 0..4 {
                w.bl(0);
            }
            w.take().0
        };
        let data = record(0);
        let t = topology(&data, 0, data.len() * 8).expect("the keyed head reads");
        assert_eq!(t.edges[0].iter().map(|v| (v.point.x, v.point.y)).collect::<Vec<_>>(), vec![(0.0, -10.0), (300.0, -10.0)]);
        assert_eq!(t.next_node, 3);
        let plain = record(32);
        assert_eq!(topology(&plain, 0, plain.len() * 8), Some(t));
        let other = record(16);
        assert!(topology(&other, 0, other.len() * 8).is_none());
    }

    /// A minimal modeler binary stream: the header (no records) and the
    /// end record, as the face bodies begin and end.
    fn body() -> Vec<u8> {
        let mut b = b"ASM BinaryFile4".to_vec();
        for v in [22300u32, 0, 0, 0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for text in ["Modeler", "229.2", "Mon Feb  6 04:27:52 2023"] {
            b.push(7);
            b.push(text.len() as u8);
            b.extend_from_slice(text.as_bytes());
        }
        for v in [1e-6f64, 1e-10] {
            b.push(6);
            b.extend_from_slice(&v.to_le_bytes());
        }
        for sub in ["End", "of", "ASM"] {
            b.push(0x0E);
            b.push(sub.len() as u8);
            b.extend_from_slice(sub.as_bytes());
        }
        b.extend_from_slice(&[0x0D, 4]);
        b.extend_from_slice(b"data");
        b
    }

    /// A graded site container in the layout of Grading-4 and Grading-5:
    /// the table, then `BL 4, BL 3` and three elements — a face (id 1,
    /// flags 801 with its BD 90, its body, its own graph of two nodes and
    /// one edge, parent 2, next face 3), the group (id 2, kind 2, its face
    /// 1) and a face (id 3, an empty graph, parent 2, previous face 1) —
    /// then the site graph, whose second edge carries the second of its
    /// three closing lists (`(), (1, 3), ()`). `topology` reads the site
    /// graph; one element too few leaves the walk short of the graph's
    /// marker.
    #[test]
    fn a_graded_site_reads_its_graph_after_the_elements() {
        let nodes = |w: &mut W, points: &[(f64, f64, f64)]| {
            w.bl(points.len() as i32 + 1);
            w.bl(points.len() as i32);
            w.bl(if points.is_empty() { 0 } else { 1 });
            for (i, &(x, y, z)) in points.iter().enumerate() {
                w.bd(x);
                w.bd(y);
                w.bd(z);
                for b in [0, 1, 0] {
                    w.bit(b);
                }
                w.bl(if i + 1 == points.len() { 0 } else { i as i32 + 2 });
            }
        };
        let edge = |w: &mut W, id: i32, ends: (i32, i32), lists: [&[i32]; 3]| {
            w.bl(0);
            w.bl(id);
            w.bl(0x30);
            w.bl(2);
            w.bl(0);
            for (kind, flags, node, fa, fb) in [(0, 0x32, ends.0, 1, 1), (2, 0xA, ends.1, 0, 0)] {
                w.bl(kind);
                w.bl(flags);
                w.bl(node);
                w.bl(fa);
                w.bl(fb);
            }
            w.bl(0);
            for list in lists {
                w.bl(list.len() as i32);
                for &v in list {
                    w.bl(v);
                }
            }
        };
        let fields = |w: &mut W, id: i32, kind: i32, flags: i32, bd: f64, six: [i32; 6], link: i32| {
            w.bl(id);
            w.bl(kind);
            w.bl(id);
            w.bl(flags);
            w.bd(bd);
            for v in six {
                w.bl(v);
            }
            w.bl(link);
        };
        let face = |w: &mut W, points: &[(f64, f64, f64)], tail: [i32; 3]| {
            w.bit(0);
            w.bit(0);
            w.code(1);
            w.raw(&[2]);
            w.raw(&body());
            for v in [3, 0, 0, 1, 0, 1, 0] {
                w.bl(v);
            }
            w.bl(0x8000_0001u32 as i32);
            nodes(w, points);
            if points.is_empty() {
                w.bl(1);
                w.bl(0);
            } else {
                w.bl(2);
                w.bl(1);
                edge(w, 1, (1, 2), [&[], &[], &[]]);
            }
            w.bl(2);
            w.bl(0);
            w.bl(0);
            for v in tail {
                w.bl(v);
            }
            w.bd(103.5);
            w.bd(422.25);
        };
        let record = |count: i32| {
            let mut w = W::new();
            w.bytes.resize(16384, 0);
            w.head_and_table(&[(8, 21, 1.0), (20, 22, 0.0)]);
            w.bl(4);
            w.bl(count);
            fields(&mut w, 1, 1, 801, 90.0, [24, 4, 3, 2, 0, 0], 1);
            face(&mut w, &[(5398.5, 3347.25, 761.5), (5398.5, 3327.25, 755.0)], [2, 0, 3]);
            fields(&mut w, 2, 2, 801, 0.0, [1, 2, 0, 2, 0, 0], 1);
            fields(&mut w, 3, 1, 769, 0.0, [4, 24, 3, 2, 0, 0], 9);
            face(&mut w, &[], [2, 1, 0]);
            w.bl(0x8000_0001u32 as i32);
            nodes(&mut w, &[(5398.5, 3347.25, 761.5), (5398.5, 3327.25, 755.0), (5433.75, 3327.25, 766.75)]);
            w.bl(3);
            w.bl(2);
            edge(&mut w, 1, (1, 2), [&[2], &[], &[]]);
            edge(&mut w, 2, (2, 3), [&[], &[1, 3], &[]]);
            w.bl(2);
            w.bl(0);
            w.take().0
        };
        let data = record(3);
        let t = topology(&data, 0, data.len() * 8).expect("the site graph reads");
        assert_eq!(t.edge_ids, vec![1, 2]);
        assert_eq!(t.next_key, 33);
        assert_eq!(t.edges[1].iter().map(|v| (v.point.x, v.point.y, v.z)).collect::<Vec<_>>(), vec![(5398.5, 3327.25, 755.0), (5433.75, 3327.25, 766.75)]);
        // Counting two elements, the walk stops at the third element's id
        // instead of the graph's marker.
        let short = record(2);
        assert!(topology(&short, 0, short.len() * 8).is_none());
    }
    // Generated from the 2026-11-25/26 walk-map evidence pack
    // (walkmap/k2_entry_tables.json + walkmap/full_records.jsonl): the
    // bit-exact elevation-point-table spans of the seven tutorial site
    // containers (`AECC_FEATURE_STYLE` records; the class body starts at
    // record bit 40; each span runs from the table head to the end of the
    // head's counted entries — `walked == count` on every container).
    const TABLES: &[(&str, &str, i32, usize, &[(i32, i32, i32)])] = &[
        // Grading-3.dwg C69: next_key 13, count 11, table 1987 bits, forms 21+21+21+21+21+21+21+21+21+21+21
        ("G3", "2f8111ea481d21a85a108a80000000000003081202a4228d847c66c73b68540480a2ac80a901a000000000038211012128a80000000000003881202a426883171aabe5b5854048522a0000000000001020480a90aa07cf70b86270a15012068ab202a40e8eac7787a45798540485a2a0000000000001120480a90ba24d2c2556f70e15012088a80000000000000081202a41285dc357cca979854048622a0000000000001220480a90ca126a073cfcb0e150120a8a80000000000001081202a4168535cbb205b84854048322a0000000000000820480a906a17385b6de8a8a150120e8a80000000000002881202a41e8c5555f3a0db3854040", 13, 1987, &[(8, 6, 21), (1, 1, 21), (9, 7, 21), (10, 8, 21), (3, 1, 21), (11, 9, 21), (4, 2, 21), (12, 10, 21), (5, 3, 21), (6, 4, 21), (7, 5, 21)]),
        // Grading-3A.dwg C69: next_key 33, count 19, table 2667 bits, forms 21+22+21+21+21+21+21+22+21+21+22+22+21+22+22+21+22+21+22
        ("G3A", "2f8111ea481d24289a108a80000000000003081202a4228d847c66c73b6854049022c0000000000001320402a920a405156405480d00000000001c108809094540000000000001c4090152134418b8d55f2dac2a024291500000000000008102405485503e7b85c313850a80903455901520747563bc3d22bcc2a0242d1500000000000008902405485d1269612ab7b870a8091b45a801523748222a0000000000000020480a904a1770d5f32a5e615012188a80000000000004881202a432849a81cf3f2c3854048a22d400a914a471160000000000000010200548e520a8a80000000000001081202a4168535cbb205b84854048aa2c0000000000000020400a915a47516a01548ed20c8a80000000000002081202a41a85ce16db7a2a2854048f22c0000000000001320402a91ea41d1500000000000005102405483d18aaabe741b670a8091f45a805523f40", 33, 2667, &[(8, 6, 21), (32, 11, 22), (1, 1, 21), (9, 7, 21), (10, 8, 21), (3, 1, 21), (11, 9, 21), (27, 0, 22), (4, 2, 21), (12, 10, 21), (20, 0, 22), (28, 2, 22), (5, 3, 21), (21, 2, 22), (29, 0, 22), (6, 4, 21), (30, 11, 22), (7, 5, 21), (31, 0, 22)]),
        // Grading-4.dwg BB4: next_key 25, count 5, table 421 bits, forms 24+22+22+24+25
        ("G4", "2f8111ea481d23282a308c300aa46290145a805520348122c0000000000000c20402a902a4111800000000000004102015482548c8", 25, 421, &[(24, 1, 24), (1, 0, 22), (2, 6, 22), (4, 4, 24), (0, 0, 25)]),
        // Grading-5.dwg BB4: next_key 28, count 5, table 421 bits, forms 22+22+25+24+24
        ("G5", "2f8111ea481d23882a028b500aa4069024580000000000001840805520552328da30c02a91ba411180000000000000410201548250", 28, 421, &[(1, 0, 22), (2, 6, 22), (0, 0, 25), (27, 1, 24), (4, 4, 24)]),
        // Grading-6.dwg 3533: next_key 7, count 0, table 61 bits, forms 
        ("G6", "2f8111ea481d20f0", 7, 61, &[]),
        // Grading-7.dwg 3533: next_key 26, count 5, table 485 bits, forms 22+25+24+24+22
        ("G7", "2f8111ea481d23482a108b0000000000000628100aa422a46519460000000000000224080552334852300000000000001620402a90aa41d16a015483d0", 26, 485, &[(8, 17, 22), (0, 0, 25), (25, 9, 24), (10, 14, 24), (7, 0, 22)]),
        // Grading-8.dwg 3533: next_key 28, count 6, table 671 bits, forms 22+24+25+24+21+22
        ("G8", "2f8111ea481d238832108b0000000000000628100aa42290a4600000000000002c40805521552328da300000000000001120402a91ba4311500000000000000102005486505268845ebff6f08090745a805520f4", 28, 671, &[(8, 17, 22), (10, 14, 24), (0, 0, 25), (27, 9, 24), (12, 2, 21), (7, 0, 22)]),
        // Labels-Parcels.dwg `Site` 0x4676: next_key 52, count 13, table
        // 1582 bits, forms 15 x13 — the parcel-site point form (the same
        // frame as 22/24, no elevation), 2026-11-28 round
        ("LP4676", "2f812a481d26886a508780000000000004481002a4a293043c00000000000037408015261494a1e0000000000001320400a929a4c50f0000000000000e102005498d2548780000000000005081002a4aa93243c0000000000003a408015265495a1e0000000000001520400a92ba4b10f0000000000000c502005496524a8780000000000002081002a49692d43c0000000000003240801525b49321e0000000000000c20400a926a49d0f00000000000007102005493d25e8780000000000006c81002a4be91e", 52, 1582, &[(40, 9, 15), (48, 23, 15), (41, 11, 15), (49, 24, 15), (42, 12, 15), (50, 26, 15), (43, 13, 15), (44, 17, 15), (37, 4, 15), (45, 18, 15), (38, 6, 15), (39, 7, 15), (47, 22, 15)]),
        // Parcel-2C.dwg `Subdivision A` 0xC38: next_key 11, count 9, table 866 bits, forms 15 x9
        ("P2C38", "2f8111ea481d21684a1087b002a42290143c00000000000010408015203484a1e0000000000000820400a909a4090f00000000000000102005481521487d002a42a90343d801520748221e0000000000000020400a904a4150f6005482d20e8780000000000000081002a41e91", 11, 866, &[(8, 1, 15), (1, 4, 15), (9, 4, 15), (2, 2, 15), (10, 0, 15), (3, 1, 15), (4, 2, 15), (5, 1, 15), (7, 2, 15)]),
    ];
    // Grading-7.dwg 3533: the counted table plus the 216 bits that follow
    // it: the element list's `BL 17, BL 11` (next free id, count) and the
    // first two elements up to the first face's body (`B 0, B 0, BS 2`) —
    // reading past count would misread them as a table entry (the
    // archived "form 11").
    const G7_TABLE_PLUS_ASM_HEADER: &str = "2f8111ea481d23482a108b0000000000000628100aa422a46519460000000000000224080552334852300000000000001620402a90aa41d16a015483d22285a10812100000800055482484a2080a20000180005554808810";

    /// The seven tutorial site containers' recorded tables, bit for bit
    /// (the 2026-11-25/26 walk-map evidence pack, machine-verified by the
    /// count-checked walk): every table walks to exactly its head's count
    /// — the position after the last counted entry is the recorded span's
    /// end — with the recorded keys, vertex indexes and forms, and the
    /// form-25 markers counted without reading point fields (they have
    /// none).
    #[test]
    fn recorded_tables_walk_to_their_count() {
        let mut census = [0usize; 26];
        for (name, hex, next_key, bits, entries) in TABLES {
            let data = hex_bytes(hex);
            let table = elevation_keys(&data, 0, *bits).expect(name);
            assert_eq!(table.next_key, *next_key, "{name}");
            assert_eq!(table.after, *bits, "{name}: the walk stops at count");
            let expect_points: Vec<_> = entries.iter().copied().filter(|e| e.2 != 25).collect();
            let expect_markers = entries.iter().filter(|e| e.2 == 25).count();
            assert_eq!(table.points, expect_points, "{name}");
            assert_eq!(table.markers, expect_markers, "{name}");
            for &(_, _, form) in &table.points {
                census[form as usize] += 1;
            }
            census[25] += table.markers;
        }
        // the corpus form census: 23 x 21 + 16 x 22 + 8 x 24 + 4 x 25
        // + the parcel-site form 15 (13 on Labels-Parcels `Site`,
        // 9 on Parcel-2C `Subdivision A`)
        assert_eq!((census[21], census[22], census[24], census[25], census[15]), (23, 16, 8, 4, 22));
    }

    /// Grading-7's counted table followed by the 216 bits after it (the
    /// element list's head and first elements), bit for bit as recorded:
    /// the walk stops at the head's count — the opening words (BL 17,
    /// BL 11, ..) would otherwise misread as a table entry (the archived
    /// "form 11", which does not exist).
    #[test]
    fn the_walk_stops_at_count_before_the_solid_stream() {
        let bytes = hex_bytes(G7_TABLE_PLUS_ASM_HEADER);
        let table = elevation_keys(&bytes, 0, bytes.len() * 8).expect("the table reads");
        assert_eq!(table.next_key, 26);
        assert_eq!(table.after, 485);
        assert_eq!(table.points, vec![(8, 17, 22), (25, 9, 24), (10, 14, 24), (7, 0, 22)]);
        assert_eq!(table.markers, 1);
    }


    /// Parcel-2C.dwg `Subdivision A`'s site container (0xC38), the whole
    /// record bit for bit: the interaction-area form. Its table carries
    /// the parcel-site form 15 (see [`elevation_keys`]); after it the
    /// container lists interaction records (kind 0, frames unmapped) and
    /// no site graph follows — the `BL 0x80000001` gate word never occurs
    /// in the record, so the topology reads `None` with the table decoded
    /// (2026-11-28 parcel-site round; the coordinates the records carry
    /// agree bit-exactly with the lot lines' own).
    const PARCEL_2C_SITE: &str = "6500830e2a2f8111ea481d21684a1087b002a42290143c00000000000010408015203484a1e0000000000000820400a909a4090f00000000000000102005481521487d002a42a90343d801520748221e0000000000000020400a904a4150f6005482d20e8780000000000000081002a41e915449089080540c0002a4791444244014030000a922459019010100c00009c077b0020ecebbf40646902426424040300000d4c3ec32842f88fd0591f459119110100c0000006ba0d0c9f0e3bf4264951440a408140300002701dec0083b3aefe91a4510a90a0500c0000000000000040fe3ca47d0244a44814030000183e869b0c387aefe925409039030100c00003326a651222234be40a46d0244e44c050300001d78de40083b3aefd0a92e41d049040500c00003326a651222234bea46d15452450150300001d78de40083b3aefe92e459059050140c000240e475014364340403000090792140d069060540c0002a4751443a43814030000000000001c01252f6921459079070140c00024124790143e43c0403000090892240c010000804cd1c4200060214cd9009340003a01c4b9e46490248c000c04299b201268000287808f380c8a049280008338739b765d000050f011e70191409260004c0d4995e2cb20001e023f68c072881240400100d4cd9509340003a01c4b9ea64d02484800201a99b201268000287808f3c4caa04921003008f3e9bae55000050f011e7899540925200182ada60efcb20001913bb98327248124c400c023cfa6eb954000143c0479c06450248100141f2d2bf5d2a800074038973d4c9a0492200040353365325d0000e80712e745934092640010670e736ecba0000a1e023cf132a81240c00c023cfa6eb9540001638f2153164902491800c04299b2f1308000287808f3a2c9a04904003008f3e9bae550000782c5b79c6934092480020301185f6c9a0001d00e25cf53268124b000e8facdb5f79440003a01c4b9f864902482800c04299b2a126800074038973f0c920491d00180853365e261000050f011e7899540924a0020301185f6c9a0000a1e023cf132a8124b400e8facdb5f7944000143c0479c06450248300141f2d2bf5d2a800074038973f0c920491e00180853365e261000050f011e7019140924c00040c675afbca20001d00e25cf53268124b800585d230bed9340003a01c4b9f864902483800201a99b20126800074038973fcc9a0492700020633ad7de51000050f011e7899540925e002c2e9185f6c9a0000a1e023ce032281293147a4203008000040a93241daa4050240908aaa9280c0200002aaa404300800004129b2405a76aa0c0100001246a5aa830040000499ad6a90240902a40903412a9090c020000102a6c90969d014090241eaaa4443008000040a932421ac4050240918aaa9210c020000102a6c92c6bdab409024b6a9024350ea4a430080000aaa9020c0200001059012c8003c05036a9ae08518c97fd96f58fe40430040f014a5aa6c042ea8ee20a0ad23f9010c0103c05226a9a81eef5fdf5e23f50fe40430040f014c1aa698f680e2442accd33f90240904a40902406a91a0c020000102a4c9046b5a640902486a90240502a4883008000040a9b24b9ab6b1024092faa4090f44292a0c0200002aaa40c300800004129b2415aa6b20c01000012e6a9ab8300400004b1aa6bd0240906a4090841ea91b0c020000102a4c9226a1b04090248ea90240d04a4ac30080000aaa9040c0200001029010c8003c050769daa0cbbff265e60b68fe40902406aaa4503008000041a9324250169e0c010000125405a983004000049d016b60c010000121405a68300400004c9016a1024091da40509aa47030080000aaa9240c0200002aaa4b030080000aaa9050c0200001029010c8003c05056b1aa0cbbff265e60b68fe40902422aaa4543008000040e932475016a20c010000123405b04090247aaaa4743008000040a932491a76a50240925aa4090541a9250c020000102a449326a1a6409024c2a90244512a4183008000040a40432000f01409ad6a82ae1d1e6b55fcc3f90240904aaa9160c020000106a4c91e405b08300400004a1016ba0c010000131405af8300400004b5016ae0401000012f405ac40902462901416a91e0c020000102a489266a5ad4090249ea90241d08a4b83008000040a93240dae6bd0240931aa409134529070c020000102901048003c05036bdaa0b787479ad57f30fe4090241a90142aa91f0c020000102a449286b9b0409024a6a9024250aa49c30080000aaa6c50c6c1b0419014a1016a1a8419014c2405014190141d016a5a94190149d026a9aa4190140e6adab419014b5026b1ac419014bd026b5ad41901499016b9ae419014c501699a6419014c90269da741901495026bdaf419014190196f5c901591015910159101591015910b5a1695a96b5916c5956d5996e59eaa8080300a0a0a0a0a0a0a0a0a08418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708418708423b280842ce4808423a4808423b6808423c680842c9080842ce6808423a680842c7480842c9480842ce8808423a880842c7880842cea808423aa808423cc80842c7e80842c9c80842cec808423ac808423d680842c8080842c9e808423ae808423d880842c8480842cf0808423b080842c8880842ce280842c8a80842ca08084186e808423ce808423b480842c7680842c9680842c8680842c9280842c7a80842c8280842cf281";

    /// Parcel-1B.dwg's site container (0xC38), the whole record bit for
    /// bit: the graph form. No elements; the standard graph follows the
    /// gate and reads — the parcel site the application wrote as a graph.
    const PARCEL_1B_SITE: &str = "6500830e2a2f8111ea481d20320300200010090a1884000c04299b20126800074038973c8c920491800180853364024d000050f011e70191409202000806a66ca849a0001d00e25cf532681242400100d4cd900934000143c0479e26550248100141f2d2bf5d2a800074038973d4c9a04903003008f3e9bae55000058e3c854c592409208006011e7d375caa0000f058b6f38d268124140060214cd9509340003a01c4b9f86490248e800c04299b2f1308000287808f3c4caa0490600283e5a57eba550000e80712e7e19240923c003010a66cbc4c20000a1e023ce032281241c00100d4cd9009340003a01c4b9fe64d02523286c8406010000081526483a6680a0481211555202180400002054d92029a266812048155548486010000081536484a6880a048120f555222180400002054992109a202812048c55548106010000081480964001e0281a669a0586e7c1815f40a8120481209555206180400002054d920a99a68812048355548206010000081480864001e0283a6899865dff932f305b47f204812035552281804000020549921280a68812048ed5548286010000081480864001e0282a6899865dff932f305b47f2048121155522a1804000020549923a80a68812048f55548306010000081480864001e028126899855c3a3cd6abf987f2048120955522c1804000020549923c80a68812048c55548386010000081480824001e0281a689985bc3a3cd6abf987f2048120d5549aa0680a028320283a0299a668320281c9a2688320283203202b6a02b2202b2202b2202b2202b2204b22cb5540401804211d9404211d2404211db404211e3404211d3404211d4404211d5404211e6404211d6404211eb404211d7404211ec404211d840420c37404211da404211e740";

    /// The interaction-area parcel-site container: the table decodes
    /// (Parcel-2C's recorded form-15 entries), the interaction records
    /// refuse, and the topology is `None` — the named partial.
    #[test]
    fn a_parcel_site_interaction_container_reads_its_table_and_refuses_by_name() {
        let data = hex_bytes(PARCEL_2C_SITE);
        let table = elevation_keys(&data, 40, data.len() * 8).expect("the form-15 table reads");
        assert_eq!(table.next_key, 11);
        assert_eq!(table.points, vec![(8, 1, 15), (1, 4, 15), (9, 4, 15), (2, 2, 15), (10, 0, 15), (3, 1, 15), (4, 2, 15), (5, 1, 15), (7, 2, 15)]);
        let end = data.len() * 8;
        // the interaction records (kind-0 elements) do not follow the
        // element grammar, and no graph follows them
        assert!(elements(&data, table.after, end).is_none());
        assert!(topology(&data, 40, end).is_none());
    }

    /// The interaction records' prefix (2026-11-29 oracle round, live-API
    /// follow-up of the #726 unnamed reference keys): each record opens
    /// `BL id, BL kind=0, BL id, BL word` — `id` is the record's lot
    /// line (the same id space the graph-form containers' edges carry,
    /// and the same slot order: Parcel-2C's records read 8, 16, 1, 9,
    /// 17, 2, 18, 3, 19, 4, 20, 5, 13, 6, 14, 7, 15 — Parcel-1B's edge
    /// list reads 8, 1, 9, 17, 2, 3, 4, 20, 5, 21, 6, 22, 7), and
    /// `word` is unnamed (the four values below). What follows the prefix is the
    /// `0xC0DE0127` marker word and the piece's raw (prefix-less)
    /// coordinate doubles; the frame's tail is unmapped, so `elements`
    /// still refuses at the first record.
    #[test]
    fn interaction_records_open_with_their_lot_line_key() {
        const RECORDS: [(usize, i32, i32); 17] = [
            (926, 8, 0x315),
            (1008, 16, 0x314),
            (1090, 1, 0x304),
            (1244, 9, 0x304),
            (1398, 17, 0x304),
            (1552, 2, 0x314),
            (1844, 18, 0x314),
            (1990, 3, 0x304),
            (2144, 19, 0x305),
            (2298, 4, 0x314),
            (2444, 20, 0x315),
            (2590, 5, 0x305),
            (2680, 13, 0x304),
            (2770, 6, 0x315),
            (2852, 14, 0x314),
            (2998, 7, 0x305),
            (3088, 15, 0x304),
        ];
        let data = hex_bytes(PARCEL_2C_SITE);
        let mut seen = std::collections::BTreeSet::new();
        for (at, id, word) in RECORDS {
            let mut bits = Bits::new(&data, at, data.len() * 8);
            assert_eq!(bits.bit_long(), Some(id), "record id at {at}");
            assert_eq!(bits.bit_long(), Some(0), "record kind at {at}");
            assert_eq!(bits.bit_long(), Some(id), "record key at {at}");
            assert_eq!(bits.bit_long(), Some(word), "record word at {at}");
            seen.insert(id);
        }
        // 17 of the header's 18 records verified; ids from the same space
        // the graph-form edges carry.
        assert_eq!(seen.len(), 17);
    }

    /// The graph-form parcel-site container reads: Parcel-1B's 13 lot
    /// lines with the recorded slot order, nodes and faces.
    #[test]
    fn a_parcel_site_graph_container_reads() {
        let data = hex_bytes(PARCEL_1B_SITE);
        let t = topology(&data, 40, data.len() * 8).expect("the parcel site's graph reads");
        assert_eq!(t.edges.len(), 13);
        assert_eq!(t.edge_ids, vec![8, 1, 9, 17, 2, 3, 4, 20, 5, 21, 6, 22, 7]);
        assert_eq!(t.next_node, 33);
        assert_eq!(t.next_key, 1);
        assert_eq!(t.face_ids, vec![1, 51, 52]);
        assert_eq!(t.outside_face_flags, 0x6);
        assert_eq!(t.outside_entries, vec![(7, 1)]);
    }

    /// Decodes the evidence pack's hex fixture strings.
    fn hex_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
            .collect()
    }

    // The 2026-11-28 corridor-site live-capture pair (the write-path probe's
    // C:\Temp\flsite\Corridor-2a-scratch.dwg, md5 2946fc0e94d4dba89f312c77e2
    // e0e101 = the oracle bytes, and its SaveAs
    // Corridor-2a-scratch-fladded.dwg, md5 75df0030648fa8af67ebdc180edac552):
    // the "Corridor Targets" site's container (handle 0x1306, owner 0x1305,
    // an AECC_FEATURE_STYLE record) before and after a second feature line
    // joined the site, bit for bit as recorded. The pair is the evidence for
    // the edges area's count-form head (see [`edges`]): `BL 1, BL 1` before,
    // `BL 2, BL 2` after.
    const CORRIDOR_BEFORE: &str = "650084c1aa2f812a481d20320300200010083a0a80801484a8373556480003d0e0e917ad82049020000ae85be272cd0000a6ea18a6f6b14092060073196f3dd5da2000198280cb24d6680002040671c4f41a02410000a0c56f4c8b14000041febc1d56c1024828001d6e93b3b76280005a5666b22f58204a405019030c020040105a4c9034050193240901405010c8003c0501405011d0ab34ee8b16defe902415014050240904aaa40901405014190140e9015910159101591015910159101592aaa0200c021097c20210982a07";
    const CORRIDOR_AFTER: &str = "650084c1aa2f812a481d20320300200010085a12840000000000181648000000000001858a04901002909506e6aac900007a1c1d22f5b040921200000000002e59200000000000135608124080002ba16f89cb3400029ba8629bdac5024850004d4e5998f16480005c7d211962d820490300398cb79eeaed10000cc14065926b340001020338e27a0d012080005062b7a6458a000020ff5e0eab60812414000eb749d9dbb140002d2b335917ac10248380000000001f1628000000000003458204a409029012c000040104a6c90740501932425014060c01000010a405014090a422aaa40cb008010041a93240d014064c9024050140432000f0140501404c174a153038299bf9010c0103c050a4050112474b213696ac6fe932415014050240904aaa409014050141d0140e9015910159101591015910159101592aaa0200c02110d42021097c20210982a07f";

    /// The corridor container at `hex` as the document reader hands it to
    /// [`crate::classes::ToolsetObject::topology`] (the record's raw
    /// bytes and the bit offset of its handle stream).
    fn corridor_container(hex: &str, handle_bits: i64) -> crate::classes::ToolsetObject {
        feature_style_container(hex, handle_bits, 0x1306, 0x1305)
    }

    /// The distinct node ids an edge run references, in id order.
    fn node_ids(t: &Topology) -> Vec<i32> {
        let mut nodes: Vec<i32> = t.edges.iter().flat_map(|e| e.iter().map(|v| v.node)).collect();
        nodes.sort_unstable();
        nodes.dedup();
        nodes
    }

    /// A container record's raw bytes and its handle-stream bit offset,
    /// as the document reader hands them to
    /// [`crate::classes::ToolsetObject::topology`].
    fn feature_style_container(hex: &str, handle_bits: i64, handle: u64, owner: u64) -> crate::classes::ToolsetObject {
        let mut object = crate::classes::ToolsetObject::new("AECC_FEATURE_STYLE", crate::types::Handle::new(handle), crate::types::Handle::new(owner));
        object.raw_dwg_data = Some(hex_bytes(hex));
        object.raw_dwg_handle_bits = handle_bits;
        object.raw_dwg_version = Some(crate::types::DxfVersion::AC1032);
        object
    }

    /// The corridor pair decodes end to end through the record reader —
    /// the before container's one edge (the auto feature line's: 5
    /// vertices over the recorded 5 nodes, one arc, the outside face
    /// entering at node 3) and the after container's two (the new feature
    /// line takes the first free id 1, the existing edge keeps id 3 and
    /// its vertex run is split at the shared intersection node, 9 nodes,
    /// next free 11) — and the container's member list front-inserts the
    /// new member (recent first).
    #[test]
    fn the_corridor_site_containers_decode_end_to_end() {
        let before = corridor_container(CORRIDOR_BEFORE, 75);
        let t = before.topology().expect("the before container decodes");
        assert_eq!(t.edge_ids, vec![3]);
        assert_eq!(t.next_node, 7);
        assert_eq!(t.next_key, 1);
        assert_eq!(node_ids(&t), vec![1, 2, 3, 4, 5]);
        assert_eq!(t.edges.len(), 1);
        assert_eq!(t.edges[0].len(), 5);
        assert_eq!(t.edges[0][2].bulge, -0.09285940132137133);
        assert_eq!(t.face_ids, vec![1]);
        assert_eq!(t.outside_face_flags, 0x6);
        assert_eq!(t.outside_entries, vec![(3, 0)]);
        assert_eq!(before.site_members(), vec![0x12f8]);

        let after = corridor_container(CORRIDOR_AFTER, 111);
        let t = after.topology().expect("the after container decodes");
        assert_eq!(t.edge_ids, vec![1, 3]);
        assert_eq!(t.next_node, 11);
        assert_eq!(t.next_key, 1);
        assert_eq!(node_ids(&t), vec![1, 2, 3, 4, 5, 7, 8, 9, 10]);
        assert_eq!(t.edges.len(), 2);
        // The new edge: the probe's three points; the split edge: the
        // original five vertices plus the intersection split vertex.
        assert_eq!(t.edges[0].len(), 4);
        assert_eq!(t.edges[1].len(), 6);
        // The intersection node both runs share, at the application's
        // computed crossing point.
        let cross = t.edges[0].iter().find(|v| v.node == 10).expect("the crossing node");
        assert_eq!((cross.point.x, cross.point.y), (4728.797556349542, 4293.19633452408));
        assert!(t.edges[1].iter().any(|v| v.node == 10));
        // The split edge keeps its arc: the original bulge is carried by
        // the two sub-arcs the split left (tangent-continuous at node 10).
        assert_eq!(t.edges[1][2].bulge, -0.024910022715961547);
        assert_eq!(t.edges[1][3].bulge, -0.0677925656019528);
        assert_eq!(t.face_ids, vec![1]);
        assert_eq!(t.outside_face_flags, 0x7);
        assert_eq!(after.site_members(), vec![0x21a8, 0x12f8]);
    }

    /// The edge area at the record's graph, for head-word probes: the
    /// fixed prefix (empty table, no elements, the graph's gate, two
    /// chained nodes) parsed by the same functions `topology` uses.
    fn probe_edges(data: &[u8]) -> Option<(Vec<Vec<TopologyVertex>>, Vec<i32>, Vec<i32>, usize, Vec<usize>, Vec<[Vec<i32>; 4]>)> {
        let end = data.len() * 8;
        let table = elevation_keys(data, 0, end)?;
        let at = elements(data, table.after, end)?;
        let mut bits = Bits::new(data, at, end);
        (bits.bit_long()? as u32 == 0x8000_0001).then_some(())?;
        let (nodes, after, _) = node_list(data, bits.pos, end)?;
        edges(data, after, end, &nodes)
    }

    /// A minimal site graph with the given edges-head words and one or
    /// two slots: `slot` is the tag of each slot's first word (`None` a
    /// free slot), then id, flags and a two-vertex run 1 -> 2.
    fn head_words(words: (i32, i32), slots: &[Option<i32>]) -> Vec<u8> {
        let mut w = W::new();
        w.head_and_table(&[]);
        w.bl(1);
        w.bl(0);
        w.bl(0x8000_0001u32 as i32);
        w.bl(3);
        w.bl(2);
        w.bl(1);
        for (x, next) in [(0.0, 2), (300.0, 0)] {
            w.bd(x);
            w.bd(-10.0);
            w.bd(0.0);
            for b in [0, 1, 0] {
                w.bit(b);
            }
            w.bl(next);
        }
        w.bl(words.0);
        w.bl(words.1);
        for slot in slots {
            match *slot {
                None => w.bl(2),
                Some(id) => {
                    w.bl(0);
                    w.bl(id);
                    w.bl(0x30);
                    w.bl(2);
                    w.bl(0);
                    for (kind, flags, node, fa, fb) in [(0, 2, 1, 1, 1), (2, 10, 2, 0, 0)] {
                        w.bl(kind);
                        w.bl(flags);
                        w.bl(node);
                        w.bl(fa);
                        w.bl(fb);
                    }
                    for _ in 0..4 {
                        w.bl(0);
                    }
                }
            }
        }
        w.take().0
    }

    /// The three head-word forms falsify each other, from the record's own
    /// bytes: the words' relation (<, =, >) names exactly one form — the
    /// count-form's equality is exactly what the standard form's rule
    /// (slots < next free) refuses, and both other relations refuse a
    /// standard head. The recorded census's standard heads (every
    /// edges-area head of the 1405-record sweep plus the corridor pair's
    /// neighbours: (2, 1) x 274, (4, 1), (8, 7), (13, 12), (34, 33),
    /// (103, 102), (170, 78/80/82), (260, 157), (90, 1), (25, 13), (4, 3),
    /// (3, 2), (12, 4), (34, 21), (37, 27), (38, 1), (40, 2), (57, 52),
    /// (259, 231), and the empty (1, 0)) all keep second < first; the
    /// count-form occurs on 47 records corpus-wide (heads `(1, 1)` x 45
    /// and `(3, 3)` x 2, every slot occupied — the corridor pair's
    /// live-captured `(1, 1)`/`(2, 2)` among them); the
    /// slots-above form only on the corridor-target containers
    /// ((1, 3) x 37, (1, 2) x 2), so the admission is deterministic and
    /// no second parse is ever tried.
    #[test]
    fn the_head_word_forms_falsify_each_other() {
        // Every recorded standard head: second word below first, so the
        // other forms' relations refuse it.
        for (first, slots) in [(2, 1), (1, 0), (4, 1), (8, 7), (13, 12), (34, 33), (103, 102), (170, 78), (170, 80), (170, 82), (260, 157), (90, 1), (25, 13), (4, 3), (3, 2), (12, 4), (34, 21), (37, 27), (38, 1), (40, 2), (57, 52), (259, 231)] {
            assert!(slots < first, "({first}, {slots})");
        }
        // The count-form heads (the corridor pair): equal words — which
        // the standard rule refuses (slots >= next free).
        for (first, slots) in [(1, 1), (2, 2)] {
            assert_eq!(first, slots);
            assert!(slots >= first);
        }
        // The slots-above heads (the corridor-target containers): the
        // second word above the first — which the standard rule refuses
        // and the equality misses.
        for (first, slots) in [(1, 2), (1, 3)] {
            assert!(slots > first);
        }
        // The embedded corridor records carry exactly those words at
        // their edges areas.
        for (hex, words) in [(CORRIDOR_BEFORE, (1, 1)), (CORRIDOR_AFTER, (2, 2))] {
            let data = hex_bytes(hex);
            let end = data.len() * 8;
            // the class body starts at record bit 40 (the container form's
            // shared header before it)
            let table = elevation_keys(&data, 40, end).expect("the table reads");
            let at = elements(&data, table.after, end).expect("the elements read");
            let mut bits = Bits::new(&data, at, end);
            assert_eq!(bits.bit_long().expect("gate") as u32, 0x8000_0001);
            // the node list consumes its entries, then the edges area's
            // two head words follow
            let (_, after_nodes, _) = node_list(&data, bits.pos, end).expect("the nodes read");
            let mut bits = Bits::new(&data, after_nodes, end);
            let (a, b) = (bits.bit_long().expect("first"), bits.bit_long().expect("second"));
            assert_eq!((a, b), words, "the recorded head words");
        }
        // The synthetic forms: a standard head keeps its id below the
        // first word; a count-form or slots-above head does not bind it
        // (the corridor records' ids 3, 5–7 above a head word of 1); a
        // free slot contradicts the corridor forms' occupied-slot count
        // (word2 == the occupied slots) but keeps its place in the
        // standard form.
        assert_eq!(probe_edges(&head_words((3, 1), &[Some(2)])).map(|(_, _, ids, _, _, _)| ids).as_deref(), Some(&[2][..]));
        assert!(probe_edges(&head_words((3, 1), &[Some(3)])).is_none());
        assert_eq!(probe_edges(&head_words((1, 1), &[Some(3)])).map(|(_, _, ids, _, _, _)| ids).as_deref(), Some(&[3][..]));
        assert_eq!(probe_edges(&head_words((2, 2), &[Some(1), Some(3)])).map(|(_, _, ids, _, _, _)| ids).as_deref(), Some(&[1, 3][..]));
        assert!(probe_edges(&head_words((1, 1), &[None])).is_none());
        assert_eq!(probe_edges(&head_words((2, 1), &[None])).map(|(edges, _, _, _, _, _)| edges.len()), Some(0));
        // The slots-above form: the recorded heads admit their recorded
        // slot structure — ids above the head word, every slot occupied;
        // a free slot or an id of 0 refuses.
        assert_eq!(probe_edges(&head_words((1, 2), &[Some(3), Some(4)])).map(|(_, _, ids, _, _, _)| ids).as_deref(), Some(&[3, 4][..]));
        assert_eq!(probe_edges(&head_words((1, 3), &[Some(5), Some(6), Some(7)])).map(|(_, _, ids, _, _, _)| ids).as_deref(), Some(&[5, 6, 7][..]));
        assert!(probe_edges(&head_words((1, 2), &[None])).is_none());
        assert!(probe_edges(&head_words((1, 3), &[Some(5), None, Some(7)])).is_none());
        assert!(probe_edges(&head_words((1, 2), &[Some(0)])).is_none());
    }

    /// A feature-style root's main stream, built to the recorded frame:
    /// `id`, the children's reference words, the empty container body and
    /// the closing (`pairs` the closing's `(1, 100)` pairs).
    pub(crate) fn root_bytes(id: i32, children: &[i32], table: (i32, i32), nodes: usize, pairs: usize) -> (Vec<u8>, usize) {
        let mut w = W::new();
        w.code(0);
        w.raw(&0x04BEu16.to_le_bytes());
        w.bl(id);
        w.bl(children.len() as i32);
        for &word in children {
            w.bl(word);
        }
        w.bl(0);
        w.bl(32);
        for b in [0, 1, 1, 1, 0, 1, 0] {
            w.bit(b);
        }
        w.bl(table.0);
        w.bl(table.1);
        w.bl(1);
        w.bl(0);
        w.bl(0x8000_0001u32 as i32);
        if nodes == 0 {
            // The moved-out empty form: next free 1, none.
            w.bl(1);
            w.bl(0);
            w.bl(0);
        } else {
            w.bl(2);
            w.bl(nodes as i32);
            w.bl(1);
            for i in 0..nodes as i32 {
                w.bd(10.0 * i as f64);
                w.bd(20.0 * i as f64);
                w.bd(0.0);
                for b in [0, 1, 0] {
                    w.bit(b);
                }
                w.bl(if i + 1 == nodes as i32 { 0 } else { i + 2 });
            }
        }
        w.bl(1);
        w.bl(0);
        w.bl(2);
        w.bl(0);
        w.bl(0);
        for _ in 0..pairs {
            w.bl(1);
            w.bl(100);
        }
        for _ in 0..6 {
            w.bl(1);
        }
        for _ in 0..6 {
            w.bl(0);
        }
        w.take()
    }

    /// A hand-built root with one made-up child reads: the child's
    /// reference word comes back and the walk ends at the frame's end —
    /// a stream a single bit short of the closing refuses.
    #[test]
    fn a_one_child_root_reads_and_the_walk_is_exact() {
        let (data, bits) = root_bytes(30, &[0x8000_020Bu32 as i32], (1, 0), 0, 3);
        assert_eq!(style_root(&data, 0, bits), Some(vec![0x8000_020Bu32 as i32]));
        // Anything past the frame's end refuses: the walk is exact, not
        // a prefix match.
        assert!(style_root(&data, 0, bits - 1).is_none());
    }

    /// The live corpus's feature-style root (Assembly-2a.dwg's handle
    /// 0x112F, the container-unknowns inventory's U-3; behind
    /// `ACADRUST_CIVIL_TUTORIALS_DIR`, the #852 pattern): the recorded
    /// record walks as one child, its class body is the frame
    /// `root_bytes` builds bit for bit, and its decode carries the
    /// recorded child, GUID and reference word.
    #[test]
    fn the_live_feature_style_root_walks() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let path = std::path::Path::new(&dir).join("Assembly-2a.dwg");
        if !path.exists() {
            return;
        }
        let doc = crate::io::dwg::DwgReader::from_file(&path).unwrap().read().unwrap();
        let arch = match doc.objects.get(&crate::types::Handle::new(0x112f)) {
            Some(crate::objects::ObjectType::Civil(a)) => a.clone(),
            _ => panic!("Assembly-2a carries the feature-style root 0x112f"),
        };
        let (data, start, end) = arch.main_stream().expect("the recorded main stream");
        assert_eq!(style_root(data, start, end), Some(vec![0x8000_01EBu32 as i32]));
        // The recorded class body is the frame bit for bit.
        let (frame, bits) = root_bytes(30, &[0x8000_01EBu32 as i32], (1, 0), 0, 3);
        assert_eq!(end - start, bits, "the recorded body's width");
        for i in 0..bits {
            let want = (frame[i / 8] >> (7 - i % 8)) & 1;
            let got = (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1;
            assert_eq!(got, want, "bit {i}");
        }
        // The decode: the recorded child, GUID and reference word.
        let root = arch.feature_style_root().expect("the recorded root decodes");
        assert_eq!(root.children, vec![0x1494u64]);
        assert_eq!(root.guids, vec!["ab87e7e522d642ca7ff2cbadfb061883".to_string()]);
        assert_eq!(root.reference_words, vec![0x8000_01EBu32 as i32]);
    }

    /// A root built to the frame reads; a word off the form refuses with
    /// it: another collection key, a table with a point, a node in the
    /// node list, the companions' closing variant, a reference word too
    /// many.
    #[test]
    fn the_root_frame_refuses_another_form() {
        let (data, bits) = root_bytes(30, &[0x8000_01EBu32 as i32, 0x8000_01ECu32 as i32], (1, 0), 0, 3);
        assert_eq!(style_root(&data, 0, bits), Some(vec![0x8000_01EBu32 as i32, 0x8000_01ECu32 as i32]));
        // Another collection key.
        let (data, bits) = root_bytes(31, &[0x8000_01EBu32 as i32], (1, 0), 0, 3);
        assert_eq!(style_root(&data, 0, bits), None);
        // A table with a point (count 1): a site container, not a root.
        let (data, bits) = root_bytes(30, &[], (1, 1), 0, 3);
        assert_eq!(style_root(&data, 0, bits), None);
        // A node in the node list: a companion, not a root.
        let (data, bits) = root_bytes(30, &[], (1, 0), 1, 3);
        assert_eq!(style_root(&data, 0, bits), None);
        // The companions' closing variant (six pairs).
        let (data, bits) = root_bytes(30, &[], (1, 0), 0, 6);
        assert_eq!(style_root(&data, 0, bits), None);
        // A stream ten bits short of the recorded form: the closing
        // cannot fit, the walk refuses.
        let (data, bits) = root_bytes(30, &[], (1, 0), 0, 3);
        assert_eq!(style_root(&data, 0, bits - 10), None);
    }
}

