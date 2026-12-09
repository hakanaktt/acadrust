//! Create Right of Way: the lot lines a site's alignments cut through its
//! parcels at an offset to both sides, cleaned up where they meet the
//! parcels' boundaries.
//!
//! Measured (a site 300 × 200 split into three parcels by lot lines
//! across it, an alignment through its middle; offset 20, both cleanups
//! fillets of 20): each parcel the alignment crosses gets one lot line on
//! each side, at the offset, from boundary to boundary; at both ends it
//! turns into the boundary on an arc tangent to both (on the side away
//! from the alignment), so the lots keep rounded corners and the right of
//! way the corner pieces; the new parcels take the cut parcel's style and
//! area label style and, like the lot lines, the given layer.

use super::site::{add_lot_line_with, site_geometry, LotLineOptions, SiteGeometry};
use super::support::invalid;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::{Handle, Vector2};
use crate::CadDocument;

/// How a right of way turns into what it meets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RowCleanup {
    /// An arc of the cleanup radius, tangent to both.
    #[default]
    Fillet,
    /// A straight cut between the two tangent points of the fillet.
    Chamfer,
    /// The lines meet as they are.
    None,
}

/// Create Right Of Way's parameters (drawing units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RightOfWay {
    pub offset: f64,
    pub boundary_radius: f64,
    pub boundary_cleanup: RowCleanup,
    pub alignment_radius: f64,
    pub alignment_cleanup: RowCleanup,
}

/// A piece of a path: start, end and the bulge between them.
type Piece = (Vector2, Vector2, f64);

fn left(v: Vector2) -> Vector2 {
    Vector2::new(-v.y, v.x)
}

/// Center, radius, start angle and sweep (signed) of an arc piece.
fn arc(p: &Piece) -> (Vector2, f64, f64, f64) {
    let (a, b, bulge) = *p;
    let sweep = 4.0 * bulge.atan();
    let chord = b - a;
    let half = chord.length() / 2.0;
    let r = half / (sweep / 2.0).sin().abs();
    let m = (a + b) * 0.5;
    // Distance from the chord's midpoint to the center, on the bulge's left.
    let d = r * (sweep / 2.0).cos() * sweep.signum();
    let c = m + left(chord.normalize()) * d;
    let start = (a.y - c.y).atan2(a.x - c.x);
    (c, r, start, sweep)
}

fn point_at(p: &Piece, t: f64) -> Vector2 {
    if p.2 == 0.0 {
        return p.0 + (p.1 - p.0) * t;
    }
    let (c, r, s, w) = arc(p);
    let a = s + w * t;
    Vector2::new(c.x + r * a.cos(), c.y + r * a.sin())
}

/// The unit tangent at `t`, in the piece's direction.
fn tangent_at(p: &Piece, t: f64) -> Vector2 {
    if p.2 == 0.0 {
        return (p.1 - p.0).normalize();
    }
    let (_, _, s, w) = arc(p);
    let a = s + w * t;
    Vector2::new(-a.sin(), a.cos()) * w.signum()
}

/// The piece offset `d` to its left (a concentric arc for an arc).
fn offset(p: &Piece, d: f64) -> Option<Piece> {
    if p.2 == 0.0 {
        let n = left((p.1 - p.0).normalize()) * d;
        return Some((p.0 + n, p.1 + n, 0.0));
    }
    let (c, r, _, w) = arc(p);
    // Left of a counterclockwise arc is towards its center.
    let r2 = r - d * w.signum();
    if r2 <= 1e-9 {
        return None;
    }
    let scale = r2 / r;
    Some((c + (p.0 - c) * scale, c + (p.1 - c) * scale, p.2))
}

/// The parameters (0..=1) where a piece meets segment `a`–`b`, with the
/// segment's parameter.
fn crossings(p: &Piece, a: Vector2, b: Vector2) -> Vec<(f64, f64)> {
    let e = b - a;
    if p.2 == 0.0 {
        let r = p.1 - p.0;
        let den = r.cross(&e);
        if den.abs() < 1e-12 {
            return Vec::new();
        }
        let t = (a - p.0).cross(&e) / den;
        let u = (a - p.0).cross(&r) / den;
        return ((-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u)).then_some((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0))).into_iter().collect();
    }
    let (c, r, s, w) = arc(p);
    // |a + e u − c| = r.
    let f = a - c;
    let (qa, qb, qc) = (e.dot(&e), 2.0 * f.dot(&e), f.dot(&f) - r * r);
    let disc = qb * qb - 4.0 * qa * qc;
    if qa < 1e-18 || disc < 0.0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for sign in [-1.0, 1.0] {
        let u = (-qb + sign * disc.sqrt()) / (2.0 * qa);
        if !(-1e-9..=1.0 + 1e-9).contains(&u) {
            continue;
        }
        let q = a + e * u;
        let ang = (q.y - c.y).atan2(q.x - c.x);
        let mut rel = (ang - s) * w.signum();
        while rel < -1e-9 {
            rel += std::f64::consts::TAU;
        }
        let t = rel / w.abs();
        if t <= 1.0 + 1e-9 {
            out.push((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)));
        }
    }
    out
}

/// Whether `p` lies on the path (within a small tolerance).
fn on_path(path: &[Piece], p: Vector2) -> bool {
    path.iter().any(|piece| {
        if piece.2 == 0.0 {
            let (a, b) = (piece.0, piece.1);
            let e = b - a;
            let t = ((p - a).dot(&e) / e.dot(&e)).clamp(0.0, 1.0);
            (a + e * t).distance(&p) < 1e-6
        } else {
            let (c, r, _, _) = arc(piece);
            (c.distance(&p) - r).abs() < 1e-6 && crossings(piece, c, p + (p - c)).iter().any(|_| true)
        }
    })
}

fn inside(ring: &[Vector2], p: Vector2) -> bool {
    let mut c = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            c = !c;
        }
    }
    c
}

/// The signed turn (counterclockwise positive) from direction `a` to `b`.
fn turn(a: Vector2, b: Vector2) -> f64 {
    a.cross(&b).atan2(a.dot(&b))
}

/// The end of a right of way line where it meets a boundary at `at`,
/// leaving into the line along `u`, the boundary going away from the
/// alignment along `w` (with `room` of it): the points (and bulges) that
/// replace the end, outward first.
fn cleanup(at: Vector2, u: Vector2, w: Vector2, room: f64, line_room: f64, radius: f64, how: RowCleanup) -> Option<(Vector2, Vector2, f64)> {
    if how == RowCleanup::None || radius <= 0.0 {
        return None;
    }
    let theta = u.dot(&w).clamp(-1.0, 1.0).acos();
    if !(1e-6..std::f64::consts::PI - 1e-6).contains(&theta) {
        return None;
    }
    let t = radius / (theta / 2.0).tan();
    if t > room + 1e-9 || t > line_room + 1e-9 {
        return None;
    }
    let (f1, f2) = (at + w * t, at + u * t);
    let bulge = match how {
        RowCleanup::Fillet => (turn(-w, u) / 4.0).tan(),
        _ => 0.0,
    };
    Some((f1, f2, bulge))
}

/// Adds the right of way of `parcels`: for each parcel and each alignment
/// of its site crossing it, a lot line `row.offset` to each side of the
/// alignment from the parcel's boundary to its boundary, cleaned up at
/// both ends (see the module). The lot lines and the parcels they make go
/// on `layer` (which must exist); the parcels take the style and area
/// label style of the parcel they cut. Returns the parcels made.
pub fn add_right_of_way(doc: &mut CadDocument, parcels: &[Handle], row: &RightOfWay, layer: Option<&str>) -> Result<Vec<Handle>, DxfError> {
    if !(row.offset > 0.0) || !row.boundary_radius.is_finite() || row.boundary_radius < 0.0 {
        return Err(invalid("the offset must be positive and the radius not negative"));
    }
    // The lines first, from the sites as they are; then each is added.
    let mut lines: Vec<(Handle, Vec<(Vector2, f64)>, LotLineOptions)> = Vec::new();
    // Measured: the parcels are cut from the highest number down (the
    // right of way parcels are numbered in that order).
    let number = |h: &Handle| match doc.get_entity(*h) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => a.parcel_face().map_or(0, |f| f.0),
            _ => 0,
        },
        _ => 0,
    };
    let mut parcels = parcels.to_vec();
    parcels.sort_by_key(|h| std::cmp::Reverse(number(h)));
    for parcel in parcels {
        let (site, style, label) = match doc.get_entity(parcel) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_PARCEL" => match a.parcel_site() {
                    Some(site) => {
                        let refs = a.typed_handles();
                        (Handle::new(site), refs.get(3).map(|r| Handle::new(r.0)).filter(|h| h.value() != 0), refs.get(4).map(|r| Handle::new(r.0)).filter(|h| h.value() != 0))
                    }
                    None => continue,
                },
                _ => continue,
            },
            _ => continue,
        };
        let SiteGeometry { alignments, faces } = site_geometry(doc, site)?;
        let Some(ring) = faces.iter().find(|f| f.0 == parcel).map(|f| f.1.clone()) else { continue };
        let options = LotLineOptions { parcel_layer: layer.map(str::to_string), parcel_style: style, area_label_style: label, attach: None };
        for path in &alignments {
            for side in [1.0, -1.0] {
                for piece in row_lines(path, &ring, side * row.offset, side, row) {
                    // Measured: a line that would end on another alignment
                    // (a parcel at an alignment crossing) is not made.
                    let ends = [piece[0].0, piece[piece.len() - 1].0];
                    if ends.iter().any(|p| alignments.iter().any(|other| !std::ptr::eq(other, path) && on_path(other, *p))) {
                        continue;
                    }
                    lines.push((site, piece, options.clone()));
                }
            }
        }
    }
    let mut made = Vec::new();
    for (site, points, options) in lines {
        let (_, parcels) = add_lot_line_with(doc, site, &points, false, layer, &options)?;
        made.extend(parcels);
    }
    Ok(made)
}

/// The right of way lines of one alignment (pieces) on one side inside
/// the parcel `ring` (counterclockwise, closed).
fn row_lines(path: &[Piece], ring: &[Vector2], d: f64, side: f64, row: &RightOfWay) -> Vec<Vec<(Vector2, f64)>> {
    // The alignment offset: each piece offset, joined end to end.
    let mut off: Vec<Piece> = path.iter().filter_map(|p| offset(p, d)).collect();
    for k in 1..off.len() {
        let joint = (off[k - 1].1 + off[k].0) * 0.5;
        off[k - 1].1 = joint;
        off[k].0 = joint;
    }
    let n = ring.len();
    // Every crossing with the ring: (piece, t, edge, u).
    let mut hits: Vec<(usize, f64, usize, f64)> = Vec::new();
    for (k, p) in off.iter().enumerate() {
        for e in 0..n {
            for (t, u) in crossings(p, ring[e], ring[(e + 1) % n]) {
                hits.push((k, t, e, u));
            }
        }
    }
    hits.sort_by(|a, b| (a.0 as f64 + a.1).total_cmp(&(b.0 as f64 + b.1)));
    hits.dedup_by(|a, b| (a.0 as f64 + a.1 - b.0 as f64 - b.1).abs() < 1e-9);
    let mut out = Vec::new();
    for w in hits.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (sa, sb) = (a.0 as f64 + a.1, b.0 as f64 + b.1);
        let mid = (sa + sb) / 2.0;
        let mk = (mid.floor() as usize).min(off.len() - 1);
        if !inside(ring, point_at(&off[mk], mid - mk as f64)) {
            continue;
        }
        // The pieces from a to b.
        let mut points: Vec<(Vector2, f64)> = Vec::new();
        for k in a.0..=b.0 {
            let p = off[k];
            let t0 = if k == a.0 { a.1 } else { 0.0 };
            let t1 = if k == b.0 { b.1 } else { 1.0 };
            if t1 - t0 < 1e-12 {
                continue;
            }
            let bulge = if p.2 == 0.0 { 0.0 } else { (4.0 * p.2.atan() * (t1 - t0) / 4.0).tan() };
            points.push((point_at(&p, t0), bulge));
            if k == b.0 {
                points.push((point_at(&p, t1), 0.0));
            }
        }
        if points.len() < 2 {
            continue;
        }
        // Away from the alignment: the offset side.
        let away = |k: usize, t: f64| left(tangent_at(&path[k.min(path.len() - 1)], t)) * side;
        let edge_dir = |e: usize, away: Vector2| {
            let v = (ring[(e + 1) % n] - ring[e]).normalize();
            if v.dot(&away) >= 0.0 { v } else { -v }
        };
        let room = |e: usize, u: f64, w: Vector2| {
            let v = ring[(e + 1) % n] - ring[e];
            let len = v.length();
            if w.dot(&v) >= 0.0 { (1.0 - u) * len } else { u * len }
        };
        let first_len = points[0].0.distance(&points[1].0);
        let last = points.len() - 1;
        let last_len = points[last].0.distance(&points[last - 1].0);
        // The start: the line leaves into the piece forwards.
        let ua = tangent_at(&off[a.0], a.1);
        let wa = edge_dir(a.2, away(a.0, a.1));
        let ub = -tangent_at(&off[b.0], b.1);
        let wb = edge_dir(b.2, away(b.0, b.1));
        let straight = |k: usize| off[k].2 == 0.0;
        let start = straight(a.0).then(|| cleanup(points[0].0, ua, wa, room(a.2, a.3, wa), first_len, row.boundary_radius, row.boundary_cleanup)).flatten();
        let end = straight(b.0).then(|| cleanup(points[last].0, ub, wb, room(b.2, b.3, wb), last_len, row.boundary_radius, row.boundary_cleanup)).flatten();
        if let Some((g1, g2, bulge)) = end {
            // Along the line to g2, then the arc out to g1 (reversed turn).
            points[last] = (g2, -bulge);
            points.push((g1, 0.0));
        }
        if let Some((f1, f2, bulge)) = start {
            points[0].0 = f2;
            points.insert(0, (f1, bulge));
        }
        out.push(points);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_ending_on_another_alignment_is_found() {
        // The vertical alignment of a crossing; the horizontal one's offset
        // line in a corner parcel starts on it.
        let other = vec![(Vector2::new(150.0, -50.0), Vector2::new(150.0, 250.0), 0.0)];
        assert!(on_path(&other, Vector2::new(150.0, 120.0)));
        assert!(!on_path(&other, Vector2::new(200.0, 120.0)));
        let curve = vec![(Vector2::new(100.0, 0.0), Vector2::new(0.0, 100.0), (std::f64::consts::FRAC_PI_2 / 4.0).tan())];
        let mid = Vector2::new(100.0 * std::f64::consts::FRAC_1_SQRT_2, 100.0 * std::f64::consts::FRAC_1_SQRT_2);
        assert!(on_path(&curve, mid) && !on_path(&curve, -mid));
    }

    #[test]
    fn a_square_parcel_gets_filleted_lines() {
        let ring = vec![Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(100.0, 200.0), Vector2::new(0.0, 200.0)];
        let path = vec![(Vector2::new(-50.0, 100.0), Vector2::new(150.0, 100.0), 0.0)];
        let row = RightOfWay { offset: 20.0, boundary_radius: 20.0, boundary_cleanup: RowCleanup::Fillet, alignment_radius: 20.0, alignment_cleanup: RowCleanup::Fillet };
        let up = row_lines(&path, &ring, 20.0, 1.0, &row);
        assert_eq!(up.len(), 1);
        let l = &up[0];
        // (0,140) arc to (20,120), line to (80,120), arc to (100,140).
        let close = |p: Vector2, x: f64, y: f64| (p.x - x).abs() < 1e-6 && (p.y - y).abs() < 1e-6;
        assert!(close(l[0].0, 0.0, 140.0) && close(l[1].0, 20.0, 120.0) && close(l[2].0, 80.0, 120.0) && close(l[3].0, 100.0, 140.0), "{l:?}");
        // Quarter arcs bending towards the lot's corner.
        assert!((l[0].1.abs() - (std::f64::consts::FRAC_PI_8).tan()).abs() < 1e-9);
        assert!(l[0].1 > 0.0 && l[2].1 > 0.0, "{l:?}");
        let down = row_lines(&path, &ring, -20.0, -1.0, &row);
        assert!(close(down[0][0].0, 0.0, 60.0) && close(down[0][1].0, 20.0, 80.0), "{down:?}");
    }
}
