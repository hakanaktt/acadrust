//! The drawn image the application keeps for a feature line, a grading
//! and a TIN surface: their extents' box (measured on every such record of
//! the grading samples).
//!
//! ```text
//! the graphic image of [`super::stormwater::graphic_image`]: kind 3 with
//! one ring at the low elevation for a flat box, else kind 8 with the low
//! ring, the high ring from its top-right corner the other way round and
//! the four corners high to low; origin the low corner + (0.1, 0.1, 0);
//! axes 0 0 1, 1 0 0, 0.2 1 0
//! ```

use crate::CadDocument;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::types::{Handle, Vector2, Vector3};

const AXES: [f64; 9] = [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.2, 1.0, 0.0];

/// A feature line's box: its points' extents and, for each arc, its
/// chord's ends moved out by the arc's sagitta (measured: every arc line
/// of the grading samples, a quarter arc of radius 10 reaching 2.071 past
/// its points each way, one of 135 degrees 5.703); with `pad`, a line straight along x (else y) given 0.4 in y (else 6.4
/// in x) past its points, as a feature line's own box (measured: every
/// straight line of the grading samples, a line along x of any length
/// 0.4, one along y 6.4).
pub(super) fn feature_line_box(points: &[(Vector3, f64)], closed: bool, pad: bool) -> (Vector3, Vector3) {
    let (mut lo, mut hi) = (Vector3::new(f64::MAX, f64::MAX, f64::MAX), Vector3::new(f64::MIN, f64::MIN, f64::MIN));
    let n = points.len();
    let mut take = |p: Vector2, z: Option<f64>| {
        (lo.x, lo.y, hi.x, hi.y) = (lo.x.min(p.x), lo.y.min(p.y), hi.x.max(p.x), hi.y.max(p.y));
        if let Some(z) = z {
            (lo.z, hi.z) = (lo.z.min(z), hi.z.max(z));
        }
    };
    for (i, (p, bulge)) in points.iter().enumerate() {
        take(Vector2::new(p.x, p.y), Some(p.z));
        let next = if i + 1 < n { Some(i + 1) } else if closed { Some(0) } else { None };
        if let Some(q) = next.filter(|_| *bulge != 0.0).map(|k| points[k].0) {
            let out = Vector2::new(bulge * (q.y - p.y) / 2.0, -bulge * (q.x - p.x) / 2.0);
            take(Vector2::new(p.x + out.x, p.y + out.y), None);
            take(Vector2::new(q.x + out.x, q.y + out.y), None);
        }
    }
    if pad && hi.y == lo.y {
        hi.y += 0.4;
    } else if pad && hi.x == lo.x {
        hi.x += 6.4;
    }
    (lo, hi)
}

/// The extents of `points`.
pub(super) fn extents(points: impl IntoIterator<Item = Vector3>) -> Option<(Vector3, Vector3)> {
    points.into_iter().fold(None, |b, p| {
        let (lo, hi) = b.unwrap_or((p, p));
        Some((Vector3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)), Vector3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z))))
    })
}

/// The box a graphic image draws and the units of its word (with its
/// closing ones); `None` when it is not one.
fn read_box(g: &[u8]) -> Option<((Vector3, Vector3), &[u8])> {
    let u = |i: usize| g.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap_or_default()));
    let f = |i: usize| g.get(i..i + 8).map(|b| f64::from_le_bytes(b.try_into().unwrap_or_default()));
    let sections = u(8)? as usize + 8;
    let word = g.get(112..sections)?;
    let mut at = sections;
    let mut points = Vec::new();
    while u(at + 4)? == 6 {
        for k in 0..u(at + 8)? as usize {
            points.push(Vector3::new(f(at + 12 + 24 * k)?, f(at + 20 + 24 * k)?, f(at + 28 + 24 * k)?));
        }
        at += u(at)? as usize;
    }
    (u(at)? == 8 && u(at + 4)? == 21).then_some(())?;
    Some((extents(points)?, word))
}

/// The face gradings of `site` (the region records of closed lines'
/// insides, see `refit_face_grading`) whose box lies over `lo`..`hi` in
/// plan.
pub(super) fn face_gradings_over(doc: &CadDocument, site: Handle, lo: Vector3, hi: Vector3) -> Vec<Handle> {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6;
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING" && a.typed_handles().len() == 5 && a.typed_handles().iter().take(4).map(|r| r.0).eq([0, site.value(), 0, 0]) => {
                    let ((l, h), _) = x.common.graphic_data.as_deref().and_then(read_box)?;
                    (near(l.x, lo.x) && near(l.y, lo.y) && near(h.x, hi.x) && near(h.y, hi.y)).then_some(x.common.handle)
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Draws entity `h` as the box `lo`..`hi`, in the image form its own
/// image (else that of another record of its class) has. A coordinate
/// within a millionth of the one drawn stays as drawn, so an image whose
/// box is unchanged keeps its bytes; a record whose class has no image in
/// the drawing is left as it is.
pub(super) fn draw_box(doc: &mut CadDocument, h: Handle, lo: Vector3, hi: Vector3) {
    let Some(EntityType::Extended(x)) = doc.get_entity(h) else { return };
    let ExtendedEntityData::Civil(a) = &x.data else { return };
    let class = a.dxf_name.clone();
    let own = x.common.graphic_data.as_deref().and_then(read_box);
    let word = match own {
        Some((_, w)) => Some(w.to_vec()),
        None => doc.entities().find_map(|e| match e {
            EntityType::Extended(y) => match &y.data {
                ExtendedEntityData::Civil(b) if b.dxf_name == class => y.common.graphic_data.as_deref().and_then(read_box).map(|(_, w)| w.to_vec()),
                _ => None,
            },
            _ => None,
        }),
    };
    let Some(word) = word else { return };
    let (mut lo, mut hi) = (lo, hi);
    if let Some(((was_lo, was_hi), _)) = own {
        let near = |v: &mut f64, was: f64| {
            if (*v - was).abs() <= 1e-6 {
                *v = was;
            }
        };
        for (v, was) in [(&mut lo.x, was_lo.x), (&mut lo.y, was_lo.y), (&mut lo.z, was_lo.z), (&mut hi.x, was_hi.x), (&mut hi.y, was_hi.y), (&mut hi.z, was_hi.z)] {
            near(v, was);
        }
        if (lo, hi) == (was_lo, was_hi) {
            return;
        }
    }
    let corner = |x: f64, y: f64, z: f64| Vector3::new(x, y, z);
    let low = vec![corner(lo.x, lo.y, lo.z), corner(hi.x, lo.y, lo.z), corner(hi.x, hi.y, lo.z), corner(lo.x, hi.y, lo.z), corner(lo.x, lo.y, lo.z)];
    let rings = if lo.z == hi.z {
        vec![low]
    } else {
        let mut rings = vec![low, vec![corner(hi.x, hi.y, hi.z), corner(hi.x, lo.y, hi.z), corner(lo.x, lo.y, hi.z), corner(lo.x, hi.y, hi.z), corner(hi.x, hi.y, hi.z)]];
        rings.extend([(hi.x, hi.y), (hi.x, lo.y), (lo.x, lo.y), (lo.x, hi.y)].iter().map(|&(x, y)| vec![corner(x, y, hi.z), corner(x, y, lo.z)]));
        rings
    };
    let units: Vec<u16> = word.chunks(2).map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)])).collect();
    let text: String = String::from_utf16_lossy(&units).trim_end_matches('\0').to_string();
    let closing = units.len() - text.encode_utf16().count();
    let kind = rings.len() as u32 + 2;
    let mut image = super::stormwater::graphic_image(kind, &text, closing, Vector3::new(lo.x + 0.1, lo.y + 0.1, lo.z), &rings);
    for (i, v) in AXES.iter().enumerate() {
        image[40 + i * 8..48 + i * 8].copy_from_slice(&v.to_le_bytes());
    }
    if let Some(e) = doc.get_entity_mut(h) {
        e.common_mut().graphic_data = Some(image);
    }
}
