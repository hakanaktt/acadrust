//! Editing a site's lot lines and parcels the way the parcel layout tools
//! do: the pieces of a lot line (its sub-entities), removing one, and
//! joining parcels into a parcel union and dissolving it again.

use super::*;
use crate::classes::aec::civil::ParcelEntry;

/// One piece of a lot line: the stretch between two nodes of its site's
/// topology — its own points and the points where other members meet it.
/// The layout tools pick and remove lot lines by these pieces (measured:
/// the bottom side of a 300 x 200 lot line crossed at x = 100 and 200 is
/// three pieces; the one from 200 to 300 starts at station 200, 100 long).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LotLinePiece {
    pub start: Vector2,
    pub end: Vector2,
    /// `tan(sweep / 4)` of an arc, positive counterclockwise; 0 straight.
    pub bulge: f64,
    /// The distance along the lot line from its first point to the start.
    pub station: f64,
    pub length: f64,
}

/// The length of the segment from `a` to `b` with `bulge`.
fn segment_length(a: Vector2, b: Vector2, bulge: f64) -> f64 {
    let chord = a.distance(&b);
    if bulge == 0.0 {
        return chord;
    }
    let half = 2.0 * bulge.atan().abs();
    chord * half / half.sin()
}

/// A lot line's container, site and edge id.
fn lot_line_site(doc: &CadDocument, segment: Handle) -> Option<(Handle, Handle, i32)> {
    let Some(EntityType::Extended(x)) = doc.get_entity(segment) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    (a.dxf_name == "AECC_PARCEL_SEGMENT").then_some(())?;
    let edge = a.parcel_segment_edge()?;
    let container = Handle::new(a.typed_handles().get(1)?.0);
    let site = object(doc, container)?.owner;
    Some((container, site, edge))
}

/// The pieces of the lot line `segment`, from its first point on (a
/// closed one back round to its first point); `None` when the record is
/// not a lot line of a site.
pub fn lot_line_pieces(doc: &CadDocument, segment: Handle) -> Option<Vec<LotLinePiece>> {
    let (container, _, edge) = lot_line_site(doc, segment)?;
    let t = object(doc, container)?.topology()?;
    let run = &t.edges[t.edge_ids.iter().position(|id| *id == edge)?];
    let mut station = 0.0;
    let mut out = Vec::new();
    for w in run.windows(2).filter(|w| w[0].node != w[1].node) {
        let length = segment_length(w[0].point, w[1].point, w[0].bulge);
        out.push(LotLinePiece { start: w[0].point, end: w[1].point, bulge: w[0].bulge, station, length });
        station += length;
    }
    Some(out)
}

/// The id the container gives each node of `a` (0 for a node it has not
/// listed yet).
fn container_node_ids(a: &Arrangement, members: &[Member]) -> Vec<i32> {
    let mut ids = vec![0; a.nodes.len()];
    for (m, edge) in members.iter().zip(&a.edges) {
        for (v, x) in edge.vertices.iter().filter(|v| !v.inserted).zip(&m.ids) {
            if x.0 > 0 {
                ids[v.node as usize - 1] = x.0;
            }
        }
        for v in edge.vertices.iter().filter(|v| v.inserted) {
            let p = a.nodes[v.node as usize - 1].0;
            if let Some(&(_, id, _)) = m.read.iter().flat_map(|r| &r.inserted).find(|(q, _, _)| same_solved_point(*q, p)) {
                ids[v.node as usize - 1] = id;
            }
        }
    }
    ids
}

/// A parcel of a site as read: its record, number, style, area label
/// style and parts.
struct SiteParcel {
    handle: u64,
    number: i32,
    style: u64,
    label_style: u64,
    parts: Vec<ParcelEntry>,
    common: EntityCommon,
}

fn site_parcel(doc: &CadDocument, h: u64) -> Option<SiteParcel> {
    let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(h)) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    let (number, parts) = a.parcel_entries()?;
    let refs = a.typed_handles();
    Some(SiteParcel { handle: h, number, style: refs.get(3).map_or(0, |r| r.0), label_style: refs.get(4).map_or(0, |r| r.0), parts, common: x.common.clone() })
}

/// The site's parcels (each once) as the container lists them.
fn site_parcels(doc: &CadDocument, parcels: &[u64]) -> Result<Vec<SiteParcel>, DxfError> {
    let mut distinct: Vec<u64> = parcels.iter().copied().filter(|h| *h != 0).collect();
    distinct.sort_unstable();
    distinct.dedup();
    distinct.iter().map(|h| site_parcel(doc, *h).ok_or_else(|| invalid("a parcel of the site cannot be read"))).collect()
}

/// The parcel records of a site: the container's parcel references
/// rewritten to the parcels whose parts cover each face (the application
/// keeps the references a union or dissolve left; this writes them anew).
fn face_owners(arrangement: &Arrangement, parcels: &[SiteParcel]) -> Vec<u64> {
    let mut owners = vec![0; arrangement.faces.len().saturating_sub(1)];
    for p in parcels {
        for f in p.parts.iter().flat_map(|e| &e.faces) {
            if let Some(n) = arrangement.face_number(*f).filter(|n| *n >= 2) {
                owners[n as usize - 2] = p.handle;
            }
        }
    }
    owners
}

/// Writes `p` again over the faces its parts name (`arrangement` gives
/// their outlines for the record's sketch).
fn rewrite_parcel(doc: &mut CadDocument, site: Handle, p: &SiteParcel, arrangement: &Arrangement) -> Result<Handle, DxfError> {
    let outline: Vec<Vec<Vector3>> = p.parts.iter().flat_map(|e| &e.faces).filter_map(|f| arrangement.face_number(*f)).flat_map(|n| arrangement.faces[n as usize - 1].outline()).collect();
    let parts: Vec<(Vector2, Vec<i32>)> = p.parts.iter().map(|e| (e.label, e.faces.clone())).collect();
    let label = parts.first().map_or(Vector2::new(0.0, 0.0), |e| e.0);
    write_parcel_parts(doc, p.common.clone(), site, p.number, label, &parts, &outline, 0.0, p.style, p.label_style)
}

/// Removes piece `piece` (see [`lot_line_pieces`]) of the lot line
/// `segment` and rebuilds its site's faces, as Delete Sub-entity does
/// (measured, D1 to D3):
///
/// * a piece that is the whole lot line removes the line's record;
/// * a closed lot line opens there: the record keeps the rest, which now
///   starts at the piece's end and runs round to its start;
/// * an open lot line loses the piece at its end, or is split in two: the
///   record keeps the part before the piece, a new record (on the line's
///   layer) the part after it.
///
/// A lot line that changes or splits leaves its edge id: its parts take
/// the container's next free ids (the application does not reuse them).
/// The faces the piece parted merge: of the parcels in a merged face the
/// one on the piece's left keeps it (else the highest numbered), and its
/// label moves to the merged face's label point (D1: Property : 3 of the
/// two parcels a removed x = 100 line parted, its label from (50, 100) to
/// (100, 100)); a face that opens to the site's outside loses its parcel
/// (D2). Parcels whose face did not change keep their label. Returns the
/// new lot line record, when the piece split the line.
pub fn remove_lot_line_piece(doc: &mut CadDocument, segment: Handle, piece: usize) -> Result<Option<Handle>, DxfError> {
    let (_, site, _) = lot_line_site(doc, segment).ok_or_else(|| invalid("the record is not a lot line of a site"))?;
    let (container, members, parcels, line_style, next) = members_of(doc, site)?;
    let mi = members.iter().position(|m| m.handle == segment.value()).ok_or_else(|| invalid("the lot line is not a member of its site"))?;
    let MemberKind::LotLine { closed } = members[mi].kind else { return Err(invalid("the record is not a lot line")) };
    let old = arrangement_of(&members, next.outside)?;
    let earlier = site_parcels(doc, &parcels)?;
    if earlier.iter().any(|p| p.parts.iter().any(|e| e.faces.len() != 1)) {
        return Err(invalid("a parcel of the site lies over several faces"));
    }
    let node_ids = container_node_ids(&old, &members);
    let edge = &old.edges[mi];
    let n = edge.vertices.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    if piece >= count {
        return Err(invalid("the lot line has no such piece"));
    }
    let left = edge.vertices[piece].faces.0;
    // The parts left: (vertex indices), each run's own points kept and the
    // nodes other members put on it dropped (their arcs' sweeps add up).
    let runs: Vec<Vec<usize>> = if closed { vec![(piece + 1..=piece + n).map(|i| i % n).collect()] } else { vec![(0..=piece).collect(), (piece + 1..n).collect()] };
    let mut parts: Vec<Part> = Vec::new();
    for run in runs.iter().filter(|r| r.len() >= 2) {
        let (mut path, mut elevations, mut ids): (Vec<PathPoint>, Vec<f64>, Vec<(i32, i32)>) = (Vec::new(), Vec::new(), Vec::new());
        let mut sweep = 0.0;
        for (j, &i) in run.iter().enumerate() {
            let v = edge.vertices[i];
            let last = j + 1 == run.len();
            if j == 0 || last || !v.inserted {
                if let Some(prev) = path.last_mut() {
                    prev.1 = (sweep != 0.0).then(|| (sweep / 4.0_f64).tan());
                }
                let (p, z) = old.nodes[v.node as usize - 1];
                path.push((p, None));
                elevations.push(z);
                ids.push((node_ids[v.node as usize - 1], 0));
                sweep = 0.0;
            }
            if !last {
                sweep += 4.0 * v.bulge.unwrap_or(0.0).atan();
            }
        }
        parts.push((path, elevations, ids, false));
    }
    let records = rebuild_lot_line(doc, segment, site, container, members, parcels, line_style, next, mi, parts, Some(left), None)?;
    Ok(records.get(1).copied())
}

/// Joins `joined` to the parcel `destination` (a parcel union, as the
/// layout tools' Parcel Union does; measured, U1): the destination takes
/// the parts of each joined parcel after its own, in the order given (each
/// keeping the label location it had), its own label stays, and the joined
/// parcels' records go. Parcels need not touch; the destination itself and
/// parcels of other sites in `joined` are passed over. The lot lines stay.
pub fn union_parcels(doc: &mut CadDocument, destination: Handle, joined: &[Handle]) -> Result<(), DxfError> {
    let site = match doc.get_entity(destination) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.parcel_site(),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| invalid("the destination is not a parcel"))?;
    let site = Handle::new(site);
    let (container, members, parcels, line_style, next) = members_of(doc, site)?;
    let mut all = site_parcels(doc, &parcels)?;
    let at = all.iter().position(|p| p.handle == destination.value()).ok_or_else(|| invalid("the destination is not a parcel of its site"))?;
    let mut taken: Vec<u64> = Vec::new();
    for h in joined {
        if *h == destination || taken.contains(&h.value()) {
            continue;
        }
        let Some(k) = all.iter().position(|p| p.handle == h.value()) else { continue };
        let parts = all[k].parts.clone();
        all[at].parts.extend(parts);
        taken.push(h.value());
    }
    if taken.is_empty() {
        return Ok(());
    }
    for h in &taken {
        doc.remove_entity(Handle::new(*h));
    }
    all.retain(|p| !taken.contains(&p.handle));
    let arrangement = arrangement_of(&members, next.outside)?;
    let owners = face_owners(&arrangement, &all);
    let arrangement = write_container(doc, container, site, &members, &owners, line_style, next)?;
    let destination = all.iter().find(|p| p.handle == destination.value()).ok_or_else(|| invalid("the destination is gone"))?;
    rewrite_parcel(doc, site, destination, &arrangement)?;
    Ok(())
}

/// Dissolves the parcel union `parcel` (Dissolve Parcel Union; measured,
/// U2): the union's record goes and each of its parts becomes a parcel
/// again, in the order of the parts, numbered after the site's highest
/// number, with its part's label location, on `layer` (the current layer:
/// measured, layer 0) and with the drawing's default parcel style and area
/// label style. A parcel of one part is left as it is (the application
/// asks for another). Returns the new parcels.
pub fn dissolve_parcel_union(doc: &mut CadDocument, parcel: Handle, layer: Option<&str>) -> Result<Vec<Handle>, DxfError> {
    let p = site_parcel(doc, parcel.value()).ok_or_else(|| invalid("the record is not a parcel"))?;
    if p.parts.len() < 2 {
        return Ok(Vec::new());
    }
    let site = match doc.get_entity(parcel) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.parcel_site().map(Handle::new),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| invalid("the record is not a parcel"))?;
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let (container, members, parcels, line_style, next) = members_of(doc, site)?;
    let mut all = site_parcels(doc, &parcels)?;
    let style = default_style_of(doc, KEY_PARCEL_STYLES).unwrap_or(p.style);
    let label_style = PARCEL_AREA_LABELS.iter().find_map(|q| super::super::labels::default_label_style(doc, *q)).unwrap_or(p.label_style);
    let last_number = all.iter().map(|q| q.number).max().unwrap_or(0);
    all.retain(|q| q.handle != parcel.value());
    doc.remove_entity(parcel);
    let mut made = Vec::new();
    for (e, number) in p.parts.iter().zip(last_number + 1..) {
        let common = EntityCommon { handle: doc.allocate_handle(), owner_handle: doc.header.model_space_block_handle, layer: layer.into(), layer_handle: Some(layer_handle), ..EntityCommon::default() };
        made.push(common.handle);
        all.push(SiteParcel { handle: common.handle.value(), number, style, label_style, parts: vec![e.clone()], common });
    }
    let arrangement = arrangement_of(&members, next.outside)?;
    let owners = face_owners(&arrangement, &all);
    let arrangement = write_container(doc, container, site, &members, &owners, line_style, next)?;
    for q in all.iter().filter(|q| made.iter().any(|h| h.value() == q.handle)) {
        rewrite_parcel(doc, site, q, &arrangement)?;
    }
    Ok(made)
}

/// The parcel whose faces hold `p` (the smallest when several do): the
/// layout tools take a parcel by a point inside it.
pub fn parcel_at(doc: &CadDocument, p: Vector2) -> Option<Handle> {
    let mut best: Option<(f64, Handle)> = None;
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        let (Some(site), Some((_, parts))) = (a.parcel_site(), a.parcel_entries()) else { continue };
        let Some(EntityType::Extended(s)) = doc.get_entity(Handle::new(site)) else { continue };
        let ExtendedEntityData::Civil(sa) = &s.data else { continue };
        let Some(t) = sa.typed_handles().get(5).and_then(|r| object(doc, Handle::new(r.0))).and_then(|o| o.topology()) else { continue };
        for f in parts.iter().flat_map(|e| &e.faces) {
            let rings = t.face_polylines(*f);
            let mut inside = false;
            let mut area = 0.0;
            for ring in &rings {
                let n = ring.len();
                for i in 0..n {
                    let (a, b) = (ring[i], ring[(i + 1) % n]);
                    area += a.cross(&b) / 2.0;
                    if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
                        inside = !inside;
                    }
                }
            }
            if inside && best.is_none_or(|b| area.abs() < b.0) {
                best = Some((area.abs(), x.common.handle));
            }
        }
    }
    best.map(|b| b.1)
}

/// A part of a lot line to write: its path, elevations, the node and key
/// ids read for its points, and whether it closes.
type Part = (Vec<PathPoint>, Vec<f64>, Vec<(i32, i32)>, bool);

/// The lot line `segment` (member `mi`) written again as `parts` (none:
/// it goes), its site's faces rebuilt and the parcels claimed again (see
/// [`remove_lot_line_piece`]); `left` is the face a removed piece had on
/// its left, which keeps a merged face. Returns the records of the parts.
#[expect(clippy::too_many_arguments, reason = "each argument is a separate part of the site state it reads or updates")]
fn rebuild_lot_line(
    doc: &mut CadDocument,
    segment: Handle,
    site: Handle,
    container: Handle,
    mut members: Vec<Member>,
    parcels: Vec<u64>,
    line_style: u64,
    mut next: NextIds,
    mi: usize,
    parts: Vec<Part>,
    left: Option<i32>,
    attach: Option<f64>,
) -> Result<Vec<Handle>, DxfError> {
    let old = arrangement_of(&members, next.outside)?;
    let earlier = site_parcels(doc, &parcels)?;
    members.remove(mi);
    let old_edge = member_edge_ids(&next, members.len() + 1).get(mi).copied();
    next.edge_ids.remove(mi);
    let (layer, layer_handle) = match doc.get_entity(segment) {
        Some(e) => (e.common().layer.clone(), e.common().layer_handle),
        None => ("0".into(), None),
    };
    let mut records = Vec::new();
    for (k, (path, elevations, ids, closed)) in parts.into_iter().enumerate() {
        let handle = if k == 0 { segment } else { doc.allocate_handle() };
        let points = path.len();
        members.push(Member { handle: handle.value(), path, elevations, elevation_points: vec![false; points], kind: MemberKind::LotLine { closed }, ids, read: None, closed: false });
        records.push(handle);
    }
    let new = arrangement_of(&members, next.outside)?;
    // Each parcel's part goes to the face its label lies in; a face two
    // parts reach keeps the one on the piece's left, else the highest
    // numbered parcel's.
    let mut claim: Vec<Option<(usize, usize)>> = vec![None; new.faces.len()];
    for (pi, p) in earlier.iter().enumerate() {
        for (ei, e) in p.parts.iter().enumerate() {
            let Some(f) = new.face_at(e.label, 0) else { continue };
            let was = old.face_number(e.faces[0]).unwrap_or(0);
            let slot = &mut claim[f as usize - 1];
            let better = match *slot {
                None => true,
                Some((qi, qe)) => {
                    let other = old.face_number(earlier[qi].parts[qe].faces[0]).unwrap_or(0);
                    (Some(was) == left && Some(other) != left) || (Some(other) != left && Some(was) != left && p.number > earlier[qi].number)
                }
            };
            if better {
                *slot = Some((pi, ei));
            }
        }
    }
    let mut kept: Vec<SiteParcel> = Vec::new();
    for (pi, p) in earlier.iter().enumerate() {
        let mut parts = Vec::new();
        for (ei, e) in p.parts.iter().enumerate() {
            let Some(f) = claim.iter().position(|c| *c == Some((pi, ei))) else { continue };
            let face = &new.faces[f];
            let was = &old.faces[old.face_number(e.faces[0]).unwrap_or(1) as usize - 1];
            let scale = 1e-9 * (1.0 + was.area());
            let label = if (face.area() - was.area()).abs() <= scale { e.label } else { face.label };
            parts.push(ParcelEntry { label, faces: vec![new.face_id(f as i32 + 1)] });
        }
        if parts.is_empty() {
            doc.remove_entity(Handle::new(p.handle));
        } else {
            kept.push(SiteParcel { parts, common: p.common.clone(), ..*p });
        }
    }
    // A face no parcel reaches (none in the measured cases) gets a parcel
    // with the drawing's defaults, as a lot line closing it would.
    let style = default_style_of(doc, KEY_PARCEL_STYLES).unwrap_or(kept.first().map_or(0, |p| p.style));
    let label_style = PARCEL_AREA_LABELS.iter().find_map(|p| super::super::labels::default_label_style(doc, *p)).unwrap_or(0);
    let mut number = earlier.iter().map(|p| p.number).max().unwrap_or(0);
    for f in 1..new.faces.len() {
        if claim[f].is_none() {
            number += 1;
            let common = EntityCommon { handle: doc.allocate_handle(), owner_handle: doc.header.model_space_block_handle, layer: layer.clone(), layer_handle, ..EntityCommon::default() };
            kept.push(SiteParcel { handle: common.handle.value(), number, style, label_style, parts: vec![ParcelEntry { label: new.faces[f].label, faces: vec![new.face_id(f as i32 + 1)] }], common });
        }
    }
    let owners = face_owners(&new, &kept);
    let ids = member_edge_ids(&next, members.len());
    // The line's attachment follows its first part with the angle given;
    // without one, the line is fixed now.
    let was = next.attachments.iter().position(|a| Some(a.edge) == old_edge);
    match (was, attach, records.first()) {
        (Some(k), Some(angle), Some(_)) => {
            let edge = ids[members.len() - records.len()];
            let a = &mut next.attachments[k];
            a.edge = edge;
            a.angle = angle;
        }
        (Some(k), _, _) => {
            next.attachments.remove(k);
        }
        _ => {}
    }
    let arrangement = write_container(doc, container, site, &members, &owners, line_style, next)?;
    for p in &kept {
        rewrite_parcel(doc, site, p, &arrangement)?;
    }
    if records.is_empty() {
        doc.remove_entity(segment);
        return Ok(Vec::new());
    }
    let first = members.len() - records.len();
    for (k, handle) in records.iter().enumerate() {
        let common = match doc.get_entity(*handle) {
            Some(e) => e.common().clone(),
            None => EntityCommon { handle: *handle, owner_handle: doc.header.model_space_block_handle, layer: layer.clone(), layer_handle, ..EntityCommon::default() },
        };
        let graphic = common.graphic_data.clone();
        write_lot_line(doc, common, ids[first + k], container, graphic)?;
    }
    Ok(records)
}

/// Writes the lot line `segment` again as `runs` (each its vertices with
/// the bulge of the segment from each, and whether it closes), as the
/// layout tools' Insert PI, Delete PI and Break Apart PI and the slide and
/// swing line edits do: the first run keeps the record, each further run
/// takes a new one on the line's layer; no runs removes the line. Points
/// the line had keep their node ids; the site's faces are rebuilt and each
/// parcel keeps the face its label lies in (see [`remove_lot_line_piece`]).
/// An attached line stays attached with the angle `attach` gives (Slide
/// Line - Edit, Swing Line - Edit), and turns fixed without it. Returns
/// the records of the runs.
pub fn set_lot_line(doc: &mut CadDocument, segment: Handle, runs: &[(Vec<(Vector2, f64)>, bool)], attach: Option<f64>) -> Result<Vec<Handle>, DxfError> {
    let (_, site, _) = lot_line_site(doc, segment).ok_or_else(|| invalid("the record is not a lot line of a site"))?;
    let (container, members, parcels, line_style, next) = members_of(doc, site)?;
    let mi = members.iter().position(|m| m.handle == segment.value()).ok_or_else(|| invalid("the lot line is not a member of its site"))?;
    let old = arrangement_of(&members, next.outside)?;
    let node_ids = container_node_ids(&old, &members);
    let id_at = |p: Vector2| old.nodes.iter().position(|(q, _)| same_solved_point(*q, p)).map_or(0, |k| node_ids[k]);
    let mut parts: Vec<Part> = Vec::new();
    for (run, closed) in runs {
        if run.len() < 2 {
            continue;
        }
        let last = run.len() - 1;
        let path: Vec<PathPoint> = run.iter().enumerate().map(|(k, (p, b))| (*p, (*b != 0.0 && (k < last || *closed)).then_some(*b))).collect();
        let ids = run.iter().map(|(p, _)| (id_at(*p), 0)).collect();
        parts.push((path, vec![0.0; run.len()], ids, *closed && run.len() >= 3));
    }
    rebuild_lot_line(doc, segment, site, container, members, parcels, line_style, next, mi, parts, None, attach)
}

/// Raises (negative: lowers) the points of the lot line `segment` by
/// `dz`, as Raise and Lower of a grading group graded from the line do:
/// the points keep their node ids, the edge its flags and the site's
/// faces stay as they were (measured: a parcel's lot line raised 1.000m
/// and lowered again). Nodes other members' crossings put on the line
/// keep their elevations.
pub fn raise_lot_line(doc: &mut CadDocument, segment: Handle, dz: f64) -> Result<(), DxfError> {
    if !dz.is_finite() {
        return Err(invalid("the height is not a number"));
    }
    let (_, site, _) = lot_line_site(doc, segment).ok_or_else(|| invalid("the record is not a lot line of a site"))?;
    let (container, mut members, parcels, line_style, next) = members_of(doc, site)?;
    let member = members.iter_mut().find(|m| m.handle == segment.value()).ok_or_else(|| invalid("the lot line is not a member of its site"))?;
    for z in &mut member.elevations {
        *z += dz;
    }
    write_container(doc, container, site, &members, &parcels, line_style, next)?;
    Ok(())
}

/// The attachment of the lot line `segment`, when the layout tools'
/// Slide Line, Swing Line or Free Form made it (see
/// [`crate::classes::aec::civil::LotLineAttachment`]); `None` for a fixed line.
pub fn lot_line_attachment(doc: &CadDocument, segment: Handle) -> Option<crate::classes::aec::civil::LotLineAttachment> {
    let (container, _, edge) = lot_line_site(doc, segment)?;
    object(doc, container)?.topology()?.attachments.into_iter().find(|a| a.edge == edge)
}
