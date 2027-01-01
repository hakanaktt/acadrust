//! Trimmed B-rep faceter for ACIS solids, regions, bodies, and surfaces.
//!
//! Each model edge is sampled once, to a chord tolerance, and every face that
//! uses it reuses that polyline. Planar faces are triangulated in the plane.
//! Cones and cylinders are ruled between their boundary rings, so the only
//! error is the shared circumferential chord. Spheres, tori, and NURBS patches
//! are evaluated on a curvature-sized parameter grid. The grid is refined until
//! the bilinear sagitta is inside the tolerance, and neighboring cells share
//! their corner parameters so the patch does not crack.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use crate::entities::acis::{
    SatBSplineSurface, SatCoedge, SatConeSurface, SatDocument, SatEllipseCurve, SatFace,
    SatIntCurve, SatLoop, SatPCurve, SatPlaneSurface, SatSphereSurface, SatSplineSurface,
    SatStraightCurve, SatTorusSurface, Sense,
};
use crate::types::{Matrix3, Vector3};

/// World-space triangles, one normal per vertex, boundary edges, and the
/// parameter lines a wireframe style draws on curved faces.
#[derive(Debug, Clone)]
pub(crate) struct Tessellation {
    pub triangles: Vec<Vector3>,
    pub normals: Vec<Vector3>,
    pub edges: Vec<Vec<Vector3>>,
    pub isolines: Vec<Vec<Vector3>>,
    /// Analytic boundary edges. These replace the matching sampled polylines.
    pub edge_curves: Vec<super::scene::Curve>,
    /// Analytic parameter lines. These replace the matching sampled isolines.
    pub isoline_curves: Vec<super::scene::Curve>,
    /// A closed analytic surface covering the whole tessellation. Set only when
    /// the model has exactly one face and that face is an untrimmed sphere or
    /// torus, so the GPU can replace the triangle fill without losing trims.
    pub surface: Option<super::scene::CurvedSurface>,
    /// Number of faces visited. Used to decide whether `surface` covers the mesh.
    face_count: u32,
    /// Triangle index range of each faceted face, in order, and whether its
    /// normals are estimated from spline derivatives. `orient_triangles`
    /// orients each range as one surface.
    face_ranges: Vec<(usize, usize, bool)>,
    /// Per-face outcome, in face order, for audits: surface type, loops the
    /// face declares, loops that resolved to a polyline, triangles emitted.
    #[cfg(test)]
    pub(crate) face_audit: Vec<(String, usize, usize, usize)>,
}

impl Tessellation {
    fn new() -> Self {
        Self {
            triangles: Vec::new(),
            normals: Vec::new(),
            edges: Vec::new(),
            isolines: Vec::new(),
            edge_curves: Vec::new(),
            isoline_curves: Vec::new(),
            surface: None,
            face_count: 0,
            face_ranges: Vec::new(),
            #[cfg(test)]
            face_audit: Vec::new(),
        }
    }
}

struct Placement {
    linear: Matrix3,
    normal_map: Matrix3,
    translation: Vector3,
    /// The caller asked for this chord tolerance. Faces then use it as
    /// given; a derived tolerance is also capped relative to each curved
    /// face's radius, which the renderer relies on.
    explicit_tolerance: bool,
}

impl Placement {
    fn from_document(document: &SatDocument) -> Self {
        let (matrix, translation, scale) = document.placement();
        let linear = Matrix3 {
            m: [
                [
                    scale * matrix[0][0],
                    scale * matrix[1][0],
                    scale * matrix[2][0],
                ],
                [
                    scale * matrix[0][1],
                    scale * matrix[1][1],
                    scale * matrix[2][1],
                ],
                [
                    scale * matrix[0][2],
                    scale * matrix[1][2],
                    scale * matrix[2][2],
                ],
            ],
        };
        let normal_map = linear
            .inverse()
            .map(|matrix| matrix.transpose())
            .unwrap_or_default();
        Self {
            linear,
            normal_map,
            translation: Vector3::new(translation[0], translation[1], translation[2]),
            explicit_tolerance: false,
        }
    }

    fn point(&self, point: Vector3) -> Vector3 {
        self.linear * point + self.translation
    }

    fn normal(&self, normal: Vector3) -> Vector3 {
        unit(self.normal_map * normal).unwrap_or(Vector3::UNIT_Z)
    }

    /// Uniform scale when the linear part is a similarity (uniform scale plus
    /// rotation/reflection). Analytic sphere and torus shaders assume one.
    fn similarity_scale(&self) -> Option<f64> {
        let columns = [
            Vector3::new(
                self.linear.m[0][0],
                self.linear.m[1][0],
                self.linear.m[2][0],
            ),
            Vector3::new(
                self.linear.m[0][1],
                self.linear.m[1][1],
                self.linear.m[2][1],
            ),
            Vector3::new(
                self.linear.m[0][2],
                self.linear.m[1][2],
                self.linear.m[2][2],
            ),
        ];
        let lengths = [
            columns[0].length(),
            columns[1].length(),
            columns[2].length(),
        ];
        let scale = lengths[0];
        if scale <= 1e-12
            || (lengths[1] - scale).abs() > scale * 1e-6
            || (lengths[2] - scale).abs() > scale * 1e-6
        {
            return None;
        }
        let tolerance = scale * scale * 1e-6;
        if columns[0].dot(&columns[1]).abs() > tolerance
            || columns[0].dot(&columns[2]).abs() > tolerance
            || columns[1].dot(&columns[2]).abs() > tolerance
        {
            return None;
        }
        Some(scale)
    }
}

/// Facet `document` with a chord tolerance derived from the model diagonal,
/// two thousandths of that diagonal.
#[cfg(test)]
pub(crate) fn tessellate(document: &SatDocument) -> Tessellation {
    tessellate_with_tolerance(document, None)
}

/// Facet `document`. `tolerance` is a chord error in the solid's own drawing
/// units, before any insert transform. `None`, zero, negative, or non-finite
/// values derive one from the model diagonal, as [`tessellate`] does.
/// Individual surfaces may still refine below the requested value, for
/// example the angular limit on full circles.
pub(crate) fn tessellate_with_tolerance(
    document: &SatDocument,
    tolerance: Option<f64>,
) -> Tessellation {
    let mut place = Placement::from_document(document);
    let tolerance = match tolerance {
        Some(value) if value.is_finite() && value > 0.0 => {
            place.explicit_tolerance = true;
            value.max(1e-6)
        }
        _ => model_tolerance(document, &place),
    };
    let mut edges = HashMap::<usize, Vec<Vector3>>::new();
    let mut tess = Tessellation::new();
    for record in &document.records {
        let Some(edge) = crate::entities::acis::SatEdge::from_record(record) else {
            continue;
        };
        let sampled: Vec<Vector3> = sample_edge(document, &edge, tolerance)
            .into_iter()
            .map(|point| place.point(point))
            .collect();
        if let Some(curves) = analytic_edge(document, &edge) {
            for curve in curves {
                let curve = super::curves::map_curve(curve, &|point| place.point(point));
                tess.edge_curves.push(curve);
            }
        } else if sampled.len() >= 2 {
            tess.edges.push(sampled.clone());
        }
        edges.insert(record.index as usize, sampled);
    }
    for record in &document.records {
        let Some(face) = SatFace::from_record(record) else {
            continue;
        };
        let first = tess.triangles.len() / 3;
        facet_face(document, &face, &edges, &place, tolerance, &mut tess);
        #[cfg(test)]
        {
            let kind = document
                .resolve(face.surface())
                .map(|surface| match SatSplineSurface::from_record(surface) {
                    Some(spline) => {
                        let name = spline
                            .definition_tokens(document)
                            .and_then(|tokens| {
                                tokens.iter().filter_map(|t| t.as_ident()).find(|i| {
                                    !matches!(
                                        *i,
                                        "{" | "forward" | "reversed" | "forward_v" | "reversed_v"
                                    )
                                })
                            })
                            .unwrap_or("?")
                            .to_string();
                        let decoded = spline.bspline(document).is_some()
                            || spline.offset_in(document).is_some();
                        let trimmed = spline_face_parameters(document, &face, &edges).is_some();
                        format!("spline-surface/{name}/decoded={decoded}/pcurves={trimmed}")
                    }
                    None => surface.entity_type.clone(),
                })
                .unwrap_or_default();
            let pointers = face_loops(document, &face);
            let resolved = pointers
                .iter()
                .filter(|pointer| loop_polyline(document, **pointer, &edges).len() >= 3)
                .count();
            tess.face_audit.push((
                kind,
                pointers.len(),
                resolved,
                tess.triangles.len() / 3 - first,
            ));
        }
        let derivative_normals = document
            .resolve(face.surface())
            .is_some_and(|surface| SatSplineSurface::from_record(surface).is_some());
        tess.face_ranges
            .push((first, tess.triangles.len() / 3, derivative_normals));
    }
    orient_triangles(&mut tess);
    orient_closed_shell(&mut tess);
    // A surface descriptor stands in for the whole triangle fill. Only trust it
    // when there is exactly one face; a mixed solid keeps its per-face mesh.
    if tess.face_count != 1 {
        tess.surface = None;
    }
    tess
}

/// The loops of every face of `document` as closed polylines (the last
/// point is not the first again), in the body's placed coordinates, curved
/// edges as chords. A planar region has one face per island: its largest
/// loop is the island's outline, the others are its holes.
pub(crate) fn face_outlines(document: &SatDocument) -> Vec<Vec<Vec<Vector3>>> {
    let place = Placement::from_document(document);
    let tolerance = model_tolerance(document, &place);
    let mut edges = HashMap::<usize, Vec<Vector3>>::new();
    for record in &document.records {
        let Some(edge) = crate::entities::acis::SatEdge::from_record(record) else {
            continue;
        };
        let sampled: Vec<Vector3> = sample_edge(document, &edge, tolerance)
            .into_iter()
            .map(|point| place.point(point))
            .collect();
        edges.insert(record.index as usize, sampled);
    }
    document
        .records
        .iter()
        .filter_map(SatFace::from_record)
        .map(|face| {
            face_loops(document, &face)
                .into_iter()
                .map(|pointer| loop_polyline(document, pointer, &edges))
                .filter(|points| points.len() >= 3)
                .collect::<Vec<_>>()
        })
        .filter(|loops| !loops.is_empty())
        .collect()
}

/// Keep raster winding consistent with the oriented surface normals. ACIS
/// loops may be listed in either direction, and a mixed winding makes a
/// double-sided conceptual pass shade alternating triangles as if they were
/// back faces.
///
/// Faces with exact normals (planes, cones, spheres, tori) orient each
/// triangle by its own normals, which also turns a folded triangle back.
///
/// Spline faces estimate normals from derivatives, and a few of those point
/// the wrong way (collapsed corners, patch borders). Flipping their triangles
/// one by one broke the winding against the neighbours, so a spline face is
/// oriented by connectivity instead: triangles that share an edge are made
/// to wind the same way, and each connected patch takes the direction its
/// normals agree with as a whole, weighted by area. A normal that still
/// opposes its triangle is then replaced by the triangle's own normal where
/// the triangle lies the same way as its neighbours.
///
/// Without recorded face ranges, all triangles count as one spline face.
fn orient_triangles(tess: &mut Tessellation) {
    let count = tess.triangles.len() / 3;
    let ranges = if tess.face_ranges.is_empty() {
        vec![(0, count, true)]
    } else {
        tess.face_ranges.clone()
    };
    for (first, last, derivative_normals) in ranges {
        let (first, last) = (first.min(count), last.min(count));
        if !derivative_normals {
            for index in first..last {
                let triangle = &mut tess.triangles[index * 3..index * 3 + 3];
                let normals = &mut tess.normals[index * 3..index * 3 + 3];
                let geometric = (triangle[1] - triangle[0]).cross(&(triangle[2] - triangle[0]));
                if geometric.dot(&(normals[0] + normals[1] + normals[2])) < 0.0 {
                    triangle.swap(1, 2);
                    normals.swap(1, 2);
                }
            }
            continue;
        }
        let flips = consistent_face_flips(
            &tess.triangles[first * 3..last * 3],
            &tess.normals[first * 3..last * 3],
        );
        for (offset, flip) in flips.into_iter().enumerate() {
            if flip {
                let index = first + offset;
                tess.triangles[index * 3..index * 3 + 3].swap(1, 2);
                tess.normals[index * 3..index * 3 + 3].swap(1, 2);
            }
        }
        repair_opposing_normals(
            &tess.triangles[first * 3..last * 3],
            &mut tess.normals[first * 3..last * 3],
        );
    }
}

/// Turn a shell whose faces point into its material outward, winding and
/// normals together.
///
/// Some drawings store whole solids inside out (every face's normal and
/// loops pointing into the material). CAD viewers light both sides, so it
/// never shows there, but a single-sided export culls every face seen from
/// outside. The largest triangles each cast a ray along their normal: from
/// a surface facing out it leaves the solid and crosses the shell an even
/// number of times, from one facing in it crosses an odd number. A clear
/// majority of odd counts turns the shell. Unlike a signed volume this holds
/// for shells with small gaps (a rod missing its end caps) and with faces
/// meeting in T-junctions; an open sheet's rays mostly meet nothing, so it
/// is left as it is.
fn orient_closed_shell(tess: &mut Tessellation) {
    // A lone face closing on itself (a reversed sphere, a void) means what it
    // says; only a solid's shell of several faces is judged as a whole.
    let count = tess.triangles.len() / 3;
    if count < 4 || tess.face_ranges.iter().filter(|(a, b, _)| b > a).count() < 2 {
        return;
    }
    let (inward, outward) = facing_votes(&tess.triangles);
    if inward < 3 || inward <= outward * 2 {
        return;
    }
    for (corners, normals) in tess
        .triangles
        .as_chunks_mut::<3>().0.iter_mut()
        .zip(tess.normals.as_chunks_mut::<3>().0.iter_mut())
    {
        corners.swap(1, 2);
        normals.swap(1, 2);
        for normal in normals {
            *normal = *normal * -1.0;
        }
    }
}

/// Ray-parity votes of the largest triangles: (facing in, facing out). See
/// [`orient_closed_shell`].
pub(crate) fn facing_votes(triangles: &[Vector3]) -> (usize, usize) {
    let count = triangles.len() / 3;
    let (low, high) = triangles.iter().fold(
        (
            Vector3::new(f64::MAX, f64::MAX, f64::MAX),
            Vector3::new(f64::MIN, f64::MIN, f64::MIN),
        ),
        |(l, h), p| {
            (
                Vector3::new(l.x.min(p.x), l.y.min(p.y), l.z.min(p.z)),
                Vector3::new(h.x.max(p.x), h.y.max(p.y), h.z.max(p.z)),
            )
        },
    );
    let diagonal = (high - low).length();
    if diagonal.is_nan() || diagonal <= 0.0 {
        return (0, 0);
    }
    let mut largest = (0..count)
        .map(|index| {
            let t = &triangles[index * 3..index * 3 + 3];
            (index, (t[1] - t[0]).cross(&(t[2] - t[0])).length())
        })
        .filter(|&(_, area)| area > 0.0)
        .collect::<Vec<_>>();
    largest.sort_by(|a, b| b.1.total_cmp(&a.1));
    // A fixed tilt keeps rays off the axis-aligned edges they would graze.
    let tilt = Vector3::new(0.0123, 0.0071, 0.0167);
    let (mut inward, mut outward) = (0usize, 0usize);
    for &(index, _) in largest.iter().take(24) {
        let t = &triangles[index * 3..index * 3 + 3];
        let Some(normal) = unit((t[1] - t[0]).cross(&(t[2] - t[0]))) else {
            continue;
        };
        let Some(direction) = unit(normal + tilt) else {
            continue;
        };
        let origin = (t[0] + t[1] + t[2]) / 3.0 + normal * (diagonal * 1e-7);
        let mut hits = 0usize;
        for other in 0..count {
            if other == index {
                continue;
            }
            let o = &triangles[other * 3..other * 3 + 3];
            if ray_hits_triangle(origin, direction, o[0], o[1], o[2]) {
                hits += 1;
            }
        }
        if hits % 2 == 1 {
            inward += 1;
        } else {
            outward += 1;
        }
    }
    (inward, outward)
}

/// Möller–Trumbore: does the ray from `origin` along `direction` cross the
/// triangle at a positive distance?
fn ray_hits_triangle(origin: Vector3, direction: Vector3, a: Vector3, b: Vector3, c: Vector3) -> bool {
    let (e1, e2) = (b - a, c - a);
    let p = direction.cross(&e2);
    let det = e1.dot(&p);
    if det.abs() < 1e-14 * e1.length() * e2.length() {
        return false;
    }
    let inverse = 1.0 / det;
    let s = origin - a;
    let u = s.dot(&p) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(&e1);
    let v = direction.dot(&q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    e2.dot(&q) * inverse > 0.0
}

/// Replace vertex normals that oppose their triangle when the triangle lies
/// the same way as its edge neighbours: then the geometry is right and the
/// normal is a bad derivative. A triangle that opposes its neighbours is a
/// fold in the triangulation; its normals are the surface's and stay.
fn repair_opposing_normals(triangles: &[Vector3], normals: &mut [Vector3]) {
    let count = triangles.len() / 3;
    let own: Vec<Option<Vector3>> = (0..count)
        .map(|index| {
            let triangle = &triangles[index * 3..index * 3 + 3];
            unit((triangle[1] - triangle[0]).cross(&(triangle[2] - triangle[0])))
        })
        .collect();
    let needs_repair: Vec<usize> = (0..count)
        .filter(|&index| {
            own[index].is_some_and(|own| {
                normals[index * 3..index * 3 + 3]
                    .iter()
                    .any(|normal| normal.dot(&own) < 0.0)
            })
        })
        .collect();
    if needs_repair.is_empty() {
        return;
    }
    let key = |point: Vector3| [point.x.to_bits(), point.y.to_bits(), point.z.to_bits()];
    let mut by_edge: HashMap<([u64; 3], [u64; 3]), Vec<usize>> = HashMap::new();
    for index in 0..count {
        for side in 0..3 {
            let (a, b) = (
                key(triangles[index * 3 + side]),
                key(triangles[index * 3 + (side + 1) % 3]),
            );
            by_edge
                .entry(if a < b { (a, b) } else { (b, a) })
                .or_default()
                .push(index);
        }
    }
    for index in needs_repair {
        let Some(own_normal) = own[index] else {
            continue;
        };
        let mut neighbours = Vector3::ZERO;
        for side in 0..3 {
            let (a, b) = (
                key(triangles[index * 3 + side]),
                key(triangles[index * 3 + (side + 1) % 3]),
            );
            let edge = if a < b { (a, b) } else { (b, a) };
            for &other in by_edge.get(&edge).map(Vec::as_slice).unwrap_or(&[]) {
                if other != index {
                    if let Some(normal) = own[other] {
                        neighbours = neighbours + normal;
                    }
                }
            }
        }
        // No neighbours to judge by: trust the triangle's own orientation.
        if neighbours.length_squared() > 1e-24 && neighbours.dot(&own_normal) <= 0.0 {
            continue;
        }
        for normal in &mut normals[index * 3..index * 3 + 3] {
            if normal.dot(&own_normal) < 0.0 {
                *normal = own_normal;
            }
        }
    }
}

/// Which triangles of one face to flip so that edge-connected triangles wind
/// the same way and each connected patch agrees with its normals overall.
fn consistent_face_flips(triangles: &[Vector3], normals: &[Vector3]) -> Vec<bool> {
    let count = triangles.len() / 3;
    let key = |point: Vector3| [point.x.to_bits(), point.y.to_bits(), point.z.to_bits()];
    // Directed edge -> triangles that contain it in that direction.
    let mut directed: HashMap<([u64; 3], [u64; 3]), Vec<usize>> = HashMap::new();
    for index in 0..count {
        for side in 0..3 {
            let a = key(triangles[index * 3 + side]);
            let b = key(triangles[index * 3 + (side + 1) % 3]);
            directed.entry((a, b)).or_default().push(index);
        }
    }
    let agreement = |index: usize| {
        let triangle = &triangles[index * 3..index * 3 + 3];
        let geometric = (triangle[1] - triangle[0]).cross(&(triangle[2] - triangle[0]));
        geometric.dot(&(normals[index * 3] + normals[index * 3 + 1] + normals[index * 3 + 2]))
    };
    // `relative[t]`: flip t relative to its patch's seed.
    let mut relative: Vec<Option<bool>> = vec![None; count];
    let mut flips = vec![false; count];
    for seed in 0..count {
        if relative[seed].is_some() {
            continue;
        }
        relative[seed] = Some(false);
        let mut patch = vec![seed];
        let mut cursor = 0;
        while cursor < patch.len() {
            let current = patch[cursor];
            cursor += 1;
            let flipped = relative[current].unwrap();
            for side in 0..3 {
                let mut a = key(triangles[current * 3 + side]);
                let mut b = key(triangles[current * 3 + (side + 1) % 3]);
                if flipped {
                    std::mem::swap(&mut a, &mut b);
                }
                // A neighbour that winds consistently holds (b, a) unflipped,
                // or (a, b) when it is itself flipped.
                for (edge, flip_neighbour) in [((b, a), false), ((a, b), true)] {
                    for &other in directed.get(&edge).map(Vec::as_slice).unwrap_or(&[]) {
                        if other != current && relative[other].is_none() {
                            relative[other] = Some(flip_neighbour);
                            patch.push(other);
                        }
                    }
                }
            }
        }
        let score: f64 = patch
            .iter()
            .map(|&index| {
                let value = agreement(index);
                if relative[index].unwrap() {
                    -value
                } else {
                    value
                }
            })
            .sum();
        for &index in &patch {
            flips[index] = relative[index].unwrap() ^ (score < 0.0);
        }
    }
    flips
}

fn facet_face(
    document: &SatDocument,
    face: &SatFace<'_>,
    edges: &HashMap<usize, Vec<Vector3>>,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    tess.face_count = tess.face_count.saturating_add(1);
    let loops = face_loops(document, face)
        .into_iter()
        .map(|pointer| loop_polyline(document, pointer, edges))
        .filter(|loop_| !loop_.is_empty())
        .collect::<Vec<_>>();
    let surface = document.resolve(face.surface());
    let sense = face.sense();
    let Some(surface) = surface else {
        return;
    };
    if let Some(plane) = SatPlaneSurface::from_record(surface) {
        let normal = place.normal(oriented(vec3(plane.normal()), sense));
        let (triangles, normals) = triangulate_plane(&loops, normal);
        tess.triangles.extend(triangles);
        tess.normals.extend(normals);
        return;
    }
    if let Some(cone) = SatConeSurface::from_record(surface) {
        facet_cone(&cone, &loops, sense, place, tolerance, tess);
        return;
    }
    if let Some(sphere) = SatSphereSurface::from_record(surface) {
        if loops.is_empty() {
            facet_sphere(&sphere, sense, place, tolerance, tess);
        } else {
            facet_trimmed_sphere(&sphere, &loops, sense, place, tolerance, tess);
        }
        return;
    }
    if let Some(torus) = SatTorusSurface::from_record(surface) {
        if loops.is_empty() {
            facet_torus(&torus, sense, place, tolerance, tess);
        } else {
            facet_trimmed_torus(&torus, &loops, sense, place, tolerance, tess);
        }
        return;
    }
    if let Some(spline) = SatSplineSurface::from_record(surface) {
        if let Some(patch) = spline
            .bspline(document)
            .or_else(|| spline.offset_in(document).map(|(patch, _)| patch))
        {
            if let Some((parameters, boundaries)) = spline_face_parameters(document, face, edges) {
                facet_trimmed_spline(
                    &patch,
                    &parameters,
                    &boundaries,
                    sense,
                    place,
                    tolerance,
                    tess,
                );
            } else {
                facet_spline(&patch, sense, place, tolerance, tess);
            }
        } else {
            // Procedural splines that save no fitted net (rolling-ball blends,
            // revolutions written with `nullbs`) would otherwise leave a hole.
            facet_procedural(
                document,
                face,
                &loops,
                edges,
                spline.revolution_in(document),
                place,
                tolerance,
                tess,
            );
        }
    }
}

/// Facet a face whose surface has no fitted B-spline net.
///
/// A surface of revolution is evaluated exactly in its p-curve parameters.
/// Any other surface, or a revolution whose parameters do not reproduce the
/// face boundary, is filled from the boundary alone: interior points are
/// interpolated from the boundary samples (inverse distance in the p-curve
/// parameters when the face has them, else in the boundary's best-fit plane).
/// The face then lies on its true edges, sharing them with its neighbours,
/// with an approximate interior instead of a hole.
///
/// ACIS runs a face's outer loop anticlockwise about the face's outward
/// normal, so the boundary's Newell normal orients the result.
#[expect(clippy::too_many_arguments, clippy::type_complexity, reason = "one argument per input of the face it tessellates, with the revolution profile as decoded")]
fn facet_procedural(
    document: &SatDocument,
    face: &SatFace<'_>,
    loops: &[Vec<Vector3>],
    edges: &HashMap<usize, Vec<Vector3>>,
    revolution: Option<((usize, Vec<f64>, Vec<[f64; 4]>), [f64; 3], [f64; 3])>,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    let rings = loops
        .iter()
        .filter(|ring| ring.len() >= 3)
        .collect::<Vec<_>>();
    let Some(outer) = rings
        .iter()
        .max_by(|a, b| polygon_area(a).total_cmp(&polygon_area(b)))
    else {
        return;
    };
    let Some(reference) = unit(newell(outer)) else {
        return;
    };
    let extent = rings
        .iter()
        .flat_map(|ring| ring.iter())
        .fold(None::<(Vector3, Vector3)>, |bounds, point| {
            Some(match bounds {
                None => (*point, *point),
                Some((low, high)) => (
                    Vector3::new(low.x.min(point.x), low.y.min(point.y), low.z.min(point.z)),
                    Vector3::new(
                        high.x.max(point.x),
                        high.y.max(point.y),
                        high.z.max(point.z),
                    ),
                ),
            })
        })
        .map_or(0.0, |(low, high)| (high - low).length());

    let pcurves = spline_face_parameters(document, face, edges);
    let exact = match (&revolution, &pcurves) {
        (Some((profile, root, axis)), Some((parameters, boundaries))) => revolution_mapping(
            profile, *root, *axis, parameters, boundaries, place, tolerance, extent,
        ),
        _ => None,
    };

    let (parameters, boundaries, point_at): (_, _, Box<dyn Fn(f64, f64) -> Vector3>) =
        if let (Some(evaluate), Some((parameters, boundaries))) = (exact, pcurves.clone()) {
            (parameters, boundaries, evaluate)
        } else {
            let (parameters, boundaries) = match pcurves {
                Some(found) => found,
                None => {
                    let east = plane_axis(reference);
                    let north = reference.cross(&east);
                    let parameters = rings
                        .iter()
                        .map(|ring| {
                            ring.iter()
                                .map(|point| (point.dot(&east), point.dot(&north)))
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>();
                    (
                        parameters,
                        rings.iter().map(|ring| (*ring).clone()).collect(),
                    )
                }
            };
            let pairs = parameters
                .iter()
                .flatten()
                .copied()
                .zip(boundaries.iter().flatten().copied())
                .collect::<Vec<_>>();
            // An affine map of the parameters fitted to the boundary carries
            // the interior; only what the boundary departs from it is
            // interpolated, so a flat face stays exactly flat.
            let base = affine_fit(&pairs);
            let samples = pairs
                .iter()
                .map(|&((u, v), point)| ((u, v), point - base(u, v)))
                .collect::<Vec<_>>();
            let interpolate = move |u: f64, v: f64| {
                let mut sum = Vector3::ZERO;
                let mut weight = 0.0;
                for &((su, sv), offset) in &samples {
                    let distance = (su - u).powi(2) + (sv - v).powi(2);
                    if distance <= 1e-24 {
                        return base(u, v) + offset;
                    }
                    let w = 1.0 / distance;
                    sum = sum + offset * w;
                    weight += w;
                }
                if weight > 0.0 {
                    base(u, v) + sum / weight
                } else {
                    base(u, v)
                }
            };
            (
                parameters,
                boundaries,
                Box::new(interpolate),
            )
        };

    let Some((uv, indices, sources)) =
        triangulate_in_lengths(&parameters, &point_at, tolerance, &boundaries)
    else {
        return;
    };
    let span = uv.iter().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(low, high), &(u, v)| (low.min(u.min(v)), high.max(u.max(v))),
    );
    let step = ((span.1 - span.0).abs() * 1e-4).max(1e-9);
    let normal_at = |u: f64, v: f64, fallback: Vector3| {
        let du = point_at(u + step, v) - point_at(u - step, v);
        let dv = point_at(u, v + step) - point_at(u, v - step);
        unit(du.cross(&dv)).unwrap_or(fallback)
    };
    let mut triangles = Vec::with_capacity(indices.len() * 3);
    let mut normals = Vec::with_capacity(indices.len() * 3);
    let mut agreement = 0.0;
    for triangle in &indices {
        let corners = triangle
            .map(|index| sources[index].unwrap_or_else(|| point_at(uv[index].0, uv[index].1)));
        let geometric = (corners[1] - corners[0]).cross(&(corners[2] - corners[0]));
        let fallback = unit(geometric).unwrap_or(reference);
        for (slot, &index) in triangle.iter().enumerate() {
            let normal = normal_at(uv[index].0, uv[index].1, fallback);
            agreement += normal.dot(&reference) * geometric.length();
            triangles.push(corners[slot]);
            normals.push(normal);
        }
    }
    // One sign for the whole face: the side its loop says is outward.
    if agreement < 0.0 {
        for normal in &mut normals {
            *normal = *normal * -1.0;
        }
    }
    tess.triangles.extend(triangles);
    tess.normals.extend(normals);
}

/// Least-squares affine map `(u, v) → point` through the given pairs; the
/// mean point where the parameters are degenerate (collinear or one point).
fn affine_fit(pairs: &[((f64, f64), Vector3)]) -> impl Fn(f64, f64) -> Vector3 + Clone {
    let count = pairs.len().max(1) as f64;
    let (mu, mv) = pairs.iter().fold((0.0, 0.0), |(a, b), &((u, v), _)| {
        (a + u / count, b + v / count)
    });
    let mean = pairs.iter().fold(Vector3::ZERO, |sum, &(_, p)| sum + p) / count;
    let (mut suu, mut suv, mut svv) = (0.0, 0.0, 0.0);
    let (mut su, mut sv) = (Vector3::ZERO, Vector3::ZERO);
    for &((u, v), point) in pairs {
        let (du, dv) = (u - mu, v - mv);
        let dp = point - mean;
        suu += du * du;
        suv += du * dv;
        svv += dv * dv;
        su = su + dp * du;
        sv = sv + dp * dv;
    }
    let det = suu * svv - suv * suv;
    let scale = (suu + svv).max(1e-300);
    let (a, b) = if det.abs() > 1e-12 * scale * scale {
        ((su * svv - sv * suv) / det, (sv * suu - su * suv) / det)
    } else {
        (Vector3::ZERO, Vector3::ZERO)
    };
    move |u: f64, v: f64| mean + a * (u - mu) + b * (v - mv)
}

/// The world-space evaluator of a surface of revolution in the face's
/// p-curve parameters, if one of its parameter conventions reproduces the
/// face boundary: profile parameter and angle in either order, the angle
/// turning either way about the axis.
#[expect(clippy::too_many_arguments, reason = "one argument per parameter of the geometry it computes")]
fn revolution_mapping(
    profile: &(usize, Vec<f64>, Vec<[f64; 4]>),
    root: [f64; 3],
    axis: [f64; 3],
    parameters: &[Vec<(f64, f64)>],
    boundaries: &[Vec<Vector3>],
    place: &Placement,
    tolerance: f64,
    extent: f64,
) -> Option<Box<dyn Fn(f64, f64) -> Vector3>> {
    let (degree, knots, control) = profile.clone();
    let root = vec3((root[0], root[1], root[2]));
    let axis = unit(vec3((axis[0], axis[1], axis[2])))?;
    let linear = place.linear;
    let translation = place.translation;
    let make = move |swap: bool, turn: f64| {
        let (knots, control) = (knots.clone(), control.clone());
        move |u: f64, v: f64| {
            let (along, angle) = if swap { (v, u) } else { (u, v) };
            let point = de_boor(
                degree,
                &knots,
                &control,
                along.clamp(knot_start(&knots, degree), knot_end(&knots, degree)),
            ) - root;
            let (sin, cos) = (angle * turn).sin_cos();
            let rotated =
                point * cos + axis.cross(&point) * sin + axis * (axis.dot(&point) * (1.0 - cos));
            linear * (rotated + root) + translation
        }
    };
    let samples = parameters
        .iter()
        .flatten()
        .zip(boundaries.iter().flatten())
        .step_by(1)
        .collect::<Vec<_>>();
    if samples.is_empty() {
        return None;
    }
    let mut best: Option<(f64, bool, f64)> = None;
    for swap in [false, true] {
        for turn in [1.0, -1.0] {
            let evaluate = make(swap, turn);
            let error = samples
                .iter()
                .map(|(&(u, v), point)| (evaluate(u, v) - **point).length())
                .fold(0.0, f64::max);
            if best.is_none_or(|(e, _, _)| error < e) {
                best = Some((error, swap, turn));
            }
        }
    }
    let (error, swap, turn) = best?;
    // P-curve and edge samples pair by count, not by arc length, so allow a
    // few chords' worth of slack before giving up on the exact surface.
    (error <= (tolerance * 8.0).max(extent * 0.02))
        .then(|| -> Box<dyn Fn(f64, f64) -> Vector3> { Box::new(make(swap, turn)) })
}

fn face_loops(
    document: &SatDocument,
    face: &SatFace<'_>,
) -> Vec<crate::entities::acis::SatPointer> {
    let mut loops = Vec::new();
    let mut cursor = face.first_loop();
    let mut guard = 0;
    while !cursor.is_null() && guard < 64 {
        loops.push(cursor);
        let Some(record) = document.resolve(cursor) else {
            break;
        };
        let Some(loop_) = SatLoop::from_record(record) else {
            break;
        };
        cursor = loop_.next_loop();
        guard += 1;
    }
    loops
}

fn loop_polyline(
    document: &SatDocument,
    pointer: crate::entities::acis::SatPointer,
    edges: &HashMap<usize, Vec<Vector3>>,
) -> Vec<Vector3> {
    let Some(record) = document.resolve(pointer) else {
        return Vec::new();
    };
    let Some(loop_) = SatLoop::from_record(record) else {
        return Vec::new();
    };
    let start = loop_.first_coedge();
    let mut cursor = start;
    let mut points = Vec::new();
    let mut guard = 0;
    while !cursor.is_null() && guard < 256 {
        let Some(record) = document.resolve(cursor) else {
            break;
        };
        let Some(coedge) = SatCoedge::from_record(record) else {
            break;
        };
        if let Some(index) = coedge.edge().index() {
            if let Some(edge) = edges.get(&index).filter(|edge| !edge.is_empty()) {
                let mut edge = edge.clone();
                if coedge.sense() == Sense::Reversed {
                    edge.reverse();
                }
                if points
                    .last()
                    .is_some_and(|last: &Vector3| (*last - edge[0]).length_squared() <= 1e-16)
                {
                    edge.remove(0);
                }
                points.extend(edge);
            }
        }
        cursor = coedge.next();
        if cursor == start {
            break;
        }
        guard += 1;
    }
    if points.len() >= 2 && (points[0] - *points.last().unwrap()).length_squared() <= 1e-16 {
        points.pop();
    }
    points
}

/// Decode the UV boundary of a spline face from its coedge p-curves.
///
/// The ordinary edge samples are retained as the source points passed to the
/// parameter triangulator. This keeps every trimmed spline face on the exact
/// same sampled boundary as adjacent faces, while the p-curves provide the
/// surface parameters needed to evaluate the interior.
/// One coedge's p-curve: its parameter samples, its 3-D samples and whether
/// the coedge is reversed.
type PCurveSegment = (Vec<(f64, f64)>, Vec<Vector3>, bool);

/// Which p-curve segments of one loop to reverse so that each starts where
/// the previous one ends. `segments` holds each coedge's p-curve samples in
/// stored order and whether the coedge is reversed.
///
/// The coedge sense alone is tried first and kept when it already closes the
/// loop. Otherwise the first segment is tried both ways and each following
/// segment takes the orientation whose start is nearest the previous end;
/// the choice with the smaller total gap wins.
fn parameter_segment_flips(segments: &[PCurveSegment]) -> Vec<bool> {
    let ends = |index: usize, flip: bool| {
        let uv = &segments[index].0;
        let (first, last) = (uv[0], uv[uv.len() - 1]);
        if flip {
            (last, first)
        } else {
            (first, last)
        }
    };
    let gap = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs().max((a.1 - b.1).abs());
    let total_gap = |flips: &[bool]| {
        (0..flips.len())
            .map(|index| {
                let next = (index + 1) % flips.len();
                gap(ends(index, flips[index]).1, ends(next, flips[next]).0)
            })
            .sum::<f64>()
    };
    let by_sense: Vec<bool> = segments.iter().map(|segment| segment.2).collect();
    let scale = segments
        .iter()
        .flat_map(|segment| segment.0.iter())
        .fold(0.0f64, |scale, (u, v)| scale.max(u.abs()).max(v.abs()))
        .max(1.0);
    let sense_gap = total_gap(&by_sense);
    if segments.len() < 3 || sense_gap <= scale * 1e-9 {
        return by_sense;
    }
    let greedy = |first: bool| {
        let mut flips = vec![first];
        for index in 1..segments.len() {
            let previous_end = ends(index - 1, flips[index - 1]).1;
            let keep = gap(ends(index, false).0, previous_end);
            let turn = gap(ends(index, true).0, previous_end);
            flips.push(turn < keep);
        }
        flips
    };
    let (forward, backward) = (greedy(false), greedy(true));
    let best = if total_gap(&forward) <= total_gap(&backward) {
        forward
    } else {
        backward
    };
    if total_gap(&best) < sense_gap {
        best
    } else {
        by_sense
    }
}

/// A loop in parameter space: its `(u, v)` points.
type ParameterLoop = Vec<(f64, f64)>;

fn spline_face_parameters(
    document: &SatDocument,
    face: &SatFace<'_>,
    edges: &HashMap<usize, Vec<Vector3>>,
) -> Option<(Vec<ParameterLoop>, Vec<Vec<Vector3>>)> {
    let mut parameters = Vec::new();
    let mut boundaries = Vec::new();
    for loop_pointer in face_loops(document, face) {
        let loop_record = document.resolve(loop_pointer)?;
        let loop_ = SatLoop::from_record(loop_record)?;
        let start = loop_.first_coedge();
        let mut cursor = start;
        let mut segments: Vec<PCurveSegment> = Vec::new();
        let mut guard = 0;
        while !cursor.is_null() && guard < 256 {
            let coedge_record = document.resolve(cursor)?;
            let coedge = SatCoedge::from_record(coedge_record)?;
            let edge_index = coedge.edge().index()?;
            let edge_points = edges.get(&edge_index)?;
            if edge_points.len() < 2 {
                return None;
            }
            let pcurve_record = document.resolve(coedge.pcurve())?;
            let pcurve = SatPCurve::from_record(pcurve_record)?;
            let uv = pcurve.sample_in(document, edge_points.len().saturating_sub(1).max(1));
            if uv.len() < 2 || uv.len() != edge_points.len() {
                return None;
            }
            let mut boundary = edge_points.clone();
            // Edge samples are oriented from the edge's start vertex, so a
            // reversed coedge walks the 3-D edge back.
            let reversed = coedge.sense() == Sense::Reversed;
            if reversed {
                boundary.reverse();
            }
            segments.push((uv, boundary, reversed));
            cursor = coedge.next();
            if cursor == start {
                break;
            }
            guard += 1;
        }
        // P-curves are stored in edge direction by some writers and in
        // coedge direction by others, so their order comes from continuity
        // around the loop rather than from the coedge sense alone.
        let flips = parameter_segment_flips(&segments);
        let mut parameter_ring: Vec<(f64, f64)> = Vec::new();
        let mut boundary_ring: Vec<Vector3> = Vec::new();
        for ((mut uv, mut boundary, _), flip) in segments.into_iter().zip(flips) {
            if flip {
                uv.reverse();
            }
            if parameter_ring
                .last()
                .zip(uv.first())
                .is_some_and(|(last, first)| {
                    (last.0 - first.0).abs() <= 1e-8 && (last.1 - first.1).abs() <= 1e-8
                })
            {
                uv.remove(0);
                boundary.remove(0);
            }
            parameter_ring.extend(uv);
            boundary_ring.extend(boundary);
        }
        if parameter_ring.len() >= 2
            && parameter_ring
                .first()
                .zip(parameter_ring.last())
                .is_some_and(|(first, last)| {
                    (first.0 - last.0).abs() <= 1e-8 && (first.1 - last.1).abs() <= 1e-8
                })
        {
            parameter_ring.pop();
            boundary_ring.pop();
        }
        if parameter_ring.len() < 3 || parameter_ring.len() != boundary_ring.len() {
            return None;
        }
        if parameter_ring
            .iter()
            .any(|(u, v)| !u.is_finite() || !v.is_finite())
            || boundary_ring
                .iter()
                .any(|point| !point.x.is_finite() || !point.y.is_finite() || !point.z.is_finite())
        {
            return None;
        }
        parameters.push(parameter_ring);
        boundaries.push(boundary_ring);
    }
    (!parameters.is_empty()).then_some((parameters, boundaries))
}

fn triangulate_plane(loops: &[Vec<Vector3>], normal: Vector3) -> (Vec<Vector3>, Vec<Vector3>) {
    let Some(outer_index) = loops
        .iter()
        .enumerate()
        .filter(|(_, loop_)| loop_.len() >= 3)
        .max_by(|(_, left), (_, right)| {
            polygon_area(left)
                .abs()
                .partial_cmp(&polygon_area(right).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
    else {
        return (Vec::new(), Vec::new());
    };
    let normal = if polygon_area(&loops[outer_index]).is_sign_negative() {
        normal * -1.0
    } else {
        normal
    };
    let axis_u = plane_axis(normal);
    let axis_v = unit(normal.cross(&axis_u)).unwrap_or(Vector3::UNIT_Y);
    let mut flat = Vec::new();
    let mut holes = Vec::new();
    let mut source = Vec::new();
    let project = |point: &Vector3| [point.dot(&axis_u), point.dot(&axis_v)];
    // Earcut expects the first ring to be the exterior and all following
    // rings to be holes. ACIS does not guarantee that loop order, so place
    // the largest projected ring first before building the flattened input.
    let ordered = std::iter::once(outer_index)
        .chain((0..loops.len()).filter(move |index| *index != outer_index));
    for (ring_index, index) in ordered.enumerate() {
        let loop_ = &loops[index];
        if loop_.len() < 3 {
            continue;
        }
        if ring_index > 0 {
            holes.push(flat.len() / 2);
        }
        for point in loop_ {
            let uv = project(point);
            flat.push(uv[0]);
            flat.push(uv[1]);
            source.push(*point);
        }
    }
    let indices = crate::render::earcut(&flat, &holes);
    let triangles = indices
        .into_iter()
        .filter_map(|index| source.get(index).copied())
        .collect::<Vec<_>>();
    let normals = vec![normal; triangles.len()];
    (triangles, normals)
}

fn triangulate_cone_loop(
    points: &[Vector3],
    frame: &ConeFrame,
    flip: bool,
    tolerance: f64,
) -> Option<(Vec<Vector3>, Vec<Vector3>)> {
    if points.len() < 3 {
        return None;
    }

    let mut parameters = Vec::with_capacity(points.len());
    let mut previous = frame.angle(points[0]);
    parameters.push((previous, frame.height(points[0])));
    for point in points.iter().skip(1) {
        let mut angle = frame.angle(*point);
        while angle - previous > PI {
            angle -= TAU;
        }
        while angle - previous < -PI {
            angle += TAU;
        }
        parameters.push((angle, frame.height(*point)));
        previous = angle;
    }

    let min_height = parameters
        .iter()
        .map(|(_, height)| *height)
        .fold(f64::INFINITY, f64::min);
    let max_height = parameters
        .iter()
        .map(|(_, height)| *height)
        .fold(f64::NEG_INFINITY, f64::max);
    if max_height - min_height <= 1e-8 {
        return None;
    }

    let (parameters, indices, sources) = triangulate_in_lengths(
        &[parameters],
        &|angle, height| frame.point_at(angle, height),
        tolerance,
        &[points.to_vec()],
    )?;
    let mut triangles = Vec::with_capacity(indices.len() * 3);
    let mut normals = Vec::with_capacity(indices.len() * 3);
    for triangle in indices {
        for index in triangle {
            let (angle, height) = parameters[index];
            let point = sources[index].unwrap_or_else(|| frame.point_at(angle, height));
            triangles.push(point);
            normals.push(frame.normal_at(point, flip));
        }
    }
    Some((triangles, normals))
}

/// Put back ring points that the triangulation left out.
///
/// Earcut deletes ring points that are exactly collinear with their
/// neighbours when it stalls, and emits zero-area ears of three collinear
/// ring points that the caller then drops. Those points are shared edge
/// samples, and leaving them out cracks the mesh against the neighbouring
/// face. Each dropped run lies on a triangle edge between two kept points
/// of the same ring; that triangle is fanned through the run (from its
/// opposite corner, or from a new centroid when several of its edges carry
/// dropped points).
fn restore_dropped_ring_points(
    triangles: Vec<[usize; 3]>,
    rings: &[(usize, usize)],
    parameters: &mut Vec<(f64, f64)>,
    sources: &mut Vec<Option<Vector3>>,
) -> Vec<[usize; 3]> {
    let mut used = vec![false; parameters.len()];
    for triangle in &triangles {
        for &index in triangle {
            used[index] = true;
        }
    }
    if used.iter().all(|used| *used) {
        return triangles;
    }
    let ring_of = |index: usize| {
        rings
            .iter()
            .copied()
            .find(|&(start, len)| index >= start && index < start + len)
    };
    let on_segment = |point: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length_squared = dx * dx + dy * dy;
        if length_squared <= 0.0 {
            return false;
        }
        let t = ((point.0 - a.0) * dx + (point.1 - a.1) * dy) / length_squared;
        let cross = (point.0 - a.0) * dy - (point.1 - a.1) * dx;
        t > 1e-12 && t < 1.0 - 1e-12 && cross.abs() <= 1e-9 * length_squared
    };
    // Dropped ring points strictly between `a` and `b` along the ring, in
    // order from `a`, when they all lie on the segment a-b.
    let dropped_between =
        |a: usize, b: usize, used: &mut Vec<bool>, parameters: &[(f64, f64)]| -> Vec<usize> {
            let Some((start, len)) = ring_of(a) else {
                return Vec::new();
            };
            if ring_of(b) != Some((start, len)) {
                return Vec::new();
            }
            let (ia, ib) = (a - start, b - start);
            for step in [1, len - 1] {
                let mut run = Vec::new();
                let mut position = (ia + step) % len;
                while position != ib && run.len() < len {
                    let index = start + position;
                    if used[index] || !on_segment(parameters[index], parameters[a], parameters[b]) {
                        run.clear();
                        break;
                    }
                    run.push(index);
                    position = (position + step) % len;
                }
                if !run.is_empty() && position == ib {
                    for &index in &run {
                        used[index] = true;
                    }
                    return run;
                }
            }
            Vec::new()
        };
    let mut result = Vec::with_capacity(triangles.len());
    for triangle in triangles {
        let runs = [0, 1, 2].map(|side| {
            dropped_between(
                triangle[side],
                triangle[(side + 1) % 3],
                &mut used,
                parameters,
            )
        });
        let sides_with_points = runs.iter().filter(|run| !run.is_empty()).count();
        if sides_with_points == 0 {
            result.push(triangle);
            continue;
        }
        if sides_with_points == 1 {
            let side = runs.iter().position(|run| !run.is_empty()).unwrap();
            let apex = triangle[(side + 2) % 3];
            let mut chain = vec![triangle[side]];
            chain.extend(runs[side].iter().copied());
            chain.push(triangle[(side + 1) % 3]);
            for pair in chain.windows(2) {
                result.push([apex, pair[0], pair[1]]);
            }
            continue;
        }
        let corners = triangle.map(|index| parameters[index]);
        let centre = parameters.len();
        parameters.push((
            (corners[0].0 + corners[1].0 + corners[2].0) / 3.0,
            (corners[0].1 + corners[1].1 + corners[2].1) / 3.0,
        ));
        sources.push(None);
        let mut polygon = Vec::new();
        for side in 0..3 {
            polygon.push(triangle[side]);
            polygon.extend(runs[side].iter().copied());
        }
        for index in 0..polygon.len() {
            result.push([centre, polygon[index], polygon[(index + 1) % polygon.len()]]);
        }
    }
    result
}

/// A triangulation in parameter space: the `(u, v)` points, the triangles
/// by point index and each boundary point's source sample (`None` for an
/// inserted point or a loop without sources).
type ParameterMesh = (Vec<(f64, f64)>, Vec<[usize; 3]>, Vec<Option<Vector3>>);

/// [`triangulate_parameters`] on a surface whose parameters are far from
/// lengths: a patch ten times longer in 3-D along u than along v, say. The
/// loops are scaled by the surface's mean speed along each parameter before
/// earcut, so its ears are reasonably shaped in 3-D instead of slivers that
/// fold across the curvature (a folded triangle faces backwards and is
/// culled like a hole). The returned parameters are the surface's own.
fn triangulate_in_lengths(
    loops: &[Vec<(f64, f64)>],
    point_at: &dyn Fn(f64, f64) -> Vector3,
    tolerance: f64,
    source_loops: &[Vec<Vector3>],
) -> Option<ParameterMesh> {
    let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for &(u, v) in loops.iter().flatten() {
        low = (low.0.min(u), low.1.min(v));
        high = (high.0.max(u), high.1.max(v));
    }
    let (span_u, span_v) = (high.0 - low.0, high.1 - low.1);
    let mut speeds = (Vec::new(), Vec::new());
    if span_u > 0.0 && span_v > 0.0 && span_u.is_finite() && span_v.is_finite() {
        let (hu, hv) = (span_u * 1e-3, span_v * 1e-3);
        for i in 0..5 {
            for j in 0..5 {
                let u = low.0 + span_u * (i as f64 + 0.5) / 5.0;
                let v = low.1 + span_v * (j as f64 + 0.5) / 5.0;
                speeds.0.push((point_at(u + hu, v) - point_at(u - hu, v)).length() / (2.0 * hu));
                speeds.1.push((point_at(u, v + hv) - point_at(u, v - hv)).length() / (2.0 * hv));
            }
        }
    }
    let median = |values: &mut Vec<f64>| {
        values.retain(|value| value.is_finite() && *value > 0.0);
        values.sort_by(f64::total_cmp);
        values.get(values.len() / 2).copied()
    };
    let (Some(su), Some(sv)) = (median(&mut speeds.0), median(&mut speeds.1)) else {
        return triangulate_parameters(loops, point_at, tolerance, Some(source_loops));
    };
    let scaled = loops
        .iter()
        .map(|ring| ring.iter().map(|&(u, v)| (u * su, v * sv)).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let (parameters, indices, sources) = triangulate_parameters(
        &scaled,
        |a, b| point_at(a / su, b / sv),
        tolerance,
        Some(source_loops),
    )?;
    let parameters = parameters
        .into_iter()
        .map(|(a, b)| (a / su, b / sv))
        .collect();
    Some((parameters, indices, sources))
}

/// Refine a trimmed parameter polygon without changing its sampled boundaries.
/// Each inserted interior midpoint is shared by all incident triangles.
fn triangulate_parameters(
    loops: &[Vec<(f64, f64)>],
    point_at: impl Fn(f64, f64) -> Vector3,
    tolerance: f64,
    source_loops: Option<&[Vec<Vector3>]>,
) -> Option<ParameterMesh> {
    let area = |ring: &Vec<(f64, f64)>| {
        (0..ring.len())
            .map(|index| {
                let (u0, v0) = ring[index];
                let (u1, v1) = ring[(index + 1) % ring.len()];
                u0 * v1 - u1 * v0
            })
            .sum::<f64>()
            .abs()
    };
    let outer = (0..loops.len())
        .filter(|&index| loops[index].len() >= 3)
        .max_by(|&left, &right| area(&loops[left]).total_cmp(&area(&loops[right])))?;
    let mut parameters = Vec::new();
    let mut sources = Vec::new();
    let mut flat = Vec::new();
    let mut holes = Vec::new();
    let mut boundary_edges = std::collections::HashSet::new();
    let mut ring_ranges = Vec::new();
    for index in std::iter::once(outer).chain((0..loops.len()).filter(|&index| index != outer)) {
        let ring = &loops[index];
        if ring.len() < 3 {
            continue;
        }
        let start = parameters.len();
        if start > 0 {
            holes.push(start);
        }
        ring_ranges.push((start, ring.len()));
        for (offset, &(u, v)) in ring.iter().enumerate() {
            flat.extend([u, v]);
            parameters.push((u, v));
            sources.push(
                source_loops
                    .and_then(|loops| loops.get(index))
                    .and_then(|ring| ring.get(offset))
                    .copied(),
            );
        }
        for offset in 0..ring.len() {
            boundary_edges.insert(edge_key(start + offset, start + (offset + 1) % ring.len()));
        }
    }
    let indices = crate::render::earcut(&flat, &holes);
    if indices.is_empty() {
        return None;
    }
    let uv_triangles = indices
        .as_chunks::<3>().0.iter()
        .map(|triangle| [triangle[0], triangle[1], triangle[2]])
        // Nearly collinear trims can leave zero-area parameter triangles.
        // On a curved surface their three evaluated points need not be
        // collinear, so emitting them would add spurious folded faces.
        .filter(|triangle| {
            let [a, b, c] = triangle.map(|index| parameters[index]);
            let u = (b.0 - a.0).abs().max((c.0 - a.0).abs());
            let v = (b.1 - a.1).abs().max((c.1 - a.1).abs());
            let cross = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            cross.abs() > 1e-12 * u.max(v).powi(2)
        })
        .collect::<Vec<_>>();
    // Those zero-area ears are often three collinear ring points, and earcut
    // also deletes collinear ring points when it stalls. Either way a shared
    // edge sample is lost, so put each back on the triangle edge spanning it.
    let mut uv_triangles =
        restore_dropped_ring_points(uv_triangles, &ring_ranges, &mut parameters, &mut sources);
    orient_uv_ccw(&parameters, &mut uv_triangles);
    delaunay_flip_interior(&parameters, &mut uv_triangles, &boundary_edges);
    let tolerance = tolerance.abs().max(1e-6);
    let max_vertices = 16_384;

    // Split only interior edges, sharing every inserted midpoint between the
    // incident triangles so the refined mesh remains conforming.
    for _ in 0..16 {
        // In insertion order: it numbers the midpoints.
        let mut split_edges = indexmap::IndexSet::new();
        for &[a, b, c] in &uv_triangles {
            let corners = [a, b, c];
            let world = corners.map(|index| {
                let (angle, height) = parameters[index];
                point_at(angle, height)
            });
            let mut longest = None;
            for side in 0..3 {
                let first = corners[side];
                let second = corners[(side + 1) % 3];
                let key = edge_key(first, second);
                let (u0, h0) = parameters[first];
                let (u1, h1) = parameters[second];
                let curved_midpoint = point_at((u0 + u1) * 0.5, (h0 + h1) * 0.5);
                let chord_midpoint = (world[side] + world[(side + 1) % 3]) * 0.5;
                let error = (curved_midpoint - chord_midpoint).length();
                let va = curved_midpoint - world[side];
                let vb = world[(side + 1) % 3] - curved_midpoint;
                let denom = va.length() * vb.length();
                let turn = if denom <= 1e-12 {
                    0.0
                } else {
                    (va.dot(&vb) / denom).clamp(-1.0, 1.0).acos()
                };
                if !boundary_edges.contains(&key) && (error > tolerance || (error > 1e-4 && turn > 0.25)) {
                    split_edges.insert(key);
                }
                let length_squared = (u1 - u0).powi(2) + (h1 - h0).powi(2);
                if !boundary_edges.contains(&key)
                    && longest.is_none_or(|(_, best_length)| length_squared > best_length)
                {
                    longest = Some((key, length_squared));
                }
            }

            let center_uv = corners
                .iter()
                .map(|index| parameters[*index])
                .fold((0.0, 0.0), |sum, point| {
                    (sum.0 + point.0 / 3.0, sum.1 + point.1 / 3.0)
                });
            let curved_center = point_at(center_uv.0, center_uv.1);
            let chord_center = (world[0] + world[1] + world[2]) / 3.0;
            let center_error = (curved_center - chord_center).length();
            if center_error > tolerance {
                if let Some((key, _)) = longest {
                    split_edges.insert(key);
                }
            }
        }

        if split_edges.is_empty() || parameters.len() + split_edges.len() > max_vertices {
            break;
        }

        let mut midpoint_indices = HashMap::new();
        for &(first, second) in &split_edges {
            let (u0, h0) = parameters[first];
            let (u1, h1) = parameters[second];
            let index = parameters.len();
            parameters.push(((u0 + u1) * 0.5, (h0 + h1) * 0.5));
            sources.push(None);
            midpoint_indices.insert((first, second), index);
        }

        let midpoint =
            |first: usize, second: usize| midpoint_indices.get(&edge_key(first, second)).copied();
        let mut refined = Vec::with_capacity(uv_triangles.len() * 2);
        for [a, b, c] in uv_triangles {
            let mab = midpoint(a, b);
            let mbc = midpoint(b, c);
            let mca = midpoint(c, a);
            match (mab, mbc, mca) {
                (None, None, None) => refined.push([a, b, c]),
                (Some(m), None, None) => refined.extend([[a, m, c], [m, b, c]]),
                (None, Some(m), None) => refined.extend([[b, m, a], [m, c, a]]),
                (None, None, Some(m)) => refined.extend([[c, m, b], [m, a, b]]),
                (Some(ab), Some(bc), None) => {
                    refined.extend([[b, bc, ab], [a, ab, c], [ab, bc, c]]);
                }
                (None, Some(bc), Some(ca)) => {
                    refined.extend([[c, ca, bc], [ca, a, b], [ca, b, bc]]);
                }
                (Some(ab), None, Some(ca)) => {
                    refined.extend([[a, ab, ca], [ab, b, c], [ab, c, ca]]);
                }
                (Some(ab), Some(bc), Some(ca)) => {
                    refined.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]])
                }
            }
        }
        orient_uv_ccw(&parameters, &mut refined);
        delaunay_flip_interior(&parameters, &mut refined, &boundary_edges);
        uv_triangles = refined;
    }

    Some((parameters, uv_triangles, sources))
}

fn orient2d(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn orient_uv_ccw(parameters: &[(f64, f64)], triangles: &mut [[usize; 3]]) {
    for tri in triangles {
        if orient2d(parameters[tri[0]], parameters[tri[1]], parameters[tri[2]]) < 0.0 {
            tri.swap(1, 2);
        }
    }
}

/// Flip interior non-Delaunay edges to eliminate sliver fans from earcut or
/// collinear boundary restoration while keeping all boundary edges fixed.
fn delaunay_flip_interior(
    parameters: &[(f64, f64)],
    triangles: &mut [[usize; 3]],
    boundary_edges: &std::collections::HashSet<(usize, usize)>,
) {
    if triangles.len() < 2 {
        return;
    }
    let incircle = |pa: (f64, f64), pb: (f64, f64), pc: (f64, f64), pd: (f64, f64)| -> (f64, f64) {
        let ax = pa.0 - pd.0;
        let ay = pa.1 - pd.1;
        let bx = pb.0 - pd.0;
        let by = pb.1 - pd.1;
        let cx = pc.0 - pd.0;
        let cy = pc.1 - pd.1;
        let scale = ax.abs().max(ay.abs()).max(bx.abs()).max(by.abs()).max(cx.abs()).max(cy.abs());
        let az = ax * ax + ay * ay;
        let bz = bx * bx + by * by;
        let cz = cx * cx + cy * cy;
        let det = ax * (by * cz - bz * cy) - ay * (bx * cz - bz * cx) + az * (bx * cy - by * cx);
        (det, scale)
    };

    let max_flips = triangles.len() * 16;
    let mut flips = 0usize;
    loop {
        let mut by_edge: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (ti, tri) in triangles.iter().enumerate() {
            for s in 0..3 {
                by_edge
                    .entry(edge_key(tri[s], tri[(s + 1) % 3]))
                    .or_default()
                    .push(ti);
            }
        }
        let mut flipped_any = false;
        let mut keys: Vec<(usize, usize)> = by_edge.keys().copied().collect();
        keys.sort_unstable();
        for (u, v) in keys {
            if flips >= max_flips {
                return;
            }
            if boundary_edges.contains(&(u, v)) {
                continue;
            }
            let Some(list) = by_edge.get(&(u, v)) else {
                continue;
            };
            if list.len() != 2 {
                continue;
            }
            let (t1, t2) = (list[0], list[1]);
            let tri1 = triangles[t1];
            let tri2 = triangles[t2];
            let Some(s1) = (0..3).find(|&s| {
                (tri1[s] == u && tri1[(s + 1) % 3] == v) || (tri1[s] == v && tri1[(s + 1) % 3] == u)
            }) else {
                continue;
            };
            let (a, b, c) = (tri1[s1], tri1[(s1 + 1) % 3], tri1[(s1 + 2) % 3]);
            let Some(s2) = (0..3).find(|&s| tri2[s] == b && tri2[(s + 1) % 3] == a) else {
                continue;
            };
            let d = tri2[(s2 + 2) % 3];
            if c == d || by_edge.get(&edge_key(c, d)).is_some_and(|v| !v.is_empty()) {
                continue;
            }
            let (pa, pb, pc, pd) = (parameters[a], parameters[b], parameters[c], parameters[d]);
            let (det, scale) = incircle(pa, pb, pc, pd);
            if scale <= 1e-12 {
                continue;
            }
            let eps_area = 1e-12 * scale * scale;
            if orient2d(pa, pd, pc) <= eps_area || orient2d(pb, pc, pd) <= eps_area {
                continue;
            }
            if det <= 1e-10 * scale * scale * scale * scale {
                continue;
            }
            // Replace t1=[a,b,c], t2=[b,a,d] with [a,d,c] and [b,c,d] (both CCW)
            for s in 0..3 {
                if let Some(v) = by_edge.get_mut(&edge_key(tri1[s], tri1[(s + 1) % 3])) {
                    v.retain(|&x| x != t1);
                }
                if let Some(v) = by_edge.get_mut(&edge_key(tri2[s], tri2[(s + 1) % 3])) {
                    v.retain(|&x| x != t2);
                }
            }
            triangles[t1] = [a, d, c];
            triangles[t2] = [b, c, d];
            for s in 0..3 {
                by_edge.entry(edge_key(triangles[t1][s], triangles[t1][(s + 1) % 3])).or_default().push(t1);
                by_edge.entry(edge_key(triangles[t2][s], triangles[t2][(s + 1) % 3])).or_default().push(t2);
            }
            flips += 1;
            flipped_any = true;
        }
        if !flipped_any {
            break;
        }
    }
}

fn edge_key(first: usize, second: usize) -> (usize, usize) {
    if first < second {
        (first, second)
    } else {
        (second, first)
    }
}

fn polygon_area(points: &[Vector3]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let normal = newell(points);
    let axis_u = plane_axis(normal);
    let axis_v = normal.cross(&axis_u);
    let mut area = 0.0;
    for index in 0..points.len() {
        let start = points[index];
        let end = points[(index + 1) % points.len()];
        let su = start.dot(&axis_u);
        let sv = start.dot(&axis_v);
        let eu = end.dot(&axis_u);
        let ev = end.dot(&axis_v);
        area += su * ev - eu * sv;
    }
    area * 0.5
}

/// Split a single cone or cylinder loop that is really two parallels joined
/// by rulings, as modelers write a seamed side face: bottom circle (or arc),
/// seam, top circle, seam back. Returns the run of points at the lowest
/// height and the run at the highest height. Any other loop, for example one
/// with a slanted or curved trim, returns `None`.
fn split_seamed_loop(
    points: &[Vector3],
    frame: &ConeFrame,
) -> Option<(Vec<Vector3>, Vec<Vector3>)> {
    let mut points = points.to_vec();
    if points.len() >= 2 && (points[0] - *points.last()?).length_squared() <= 1e-16 {
        points.pop();
    }
    let count = points.len();
    if count < 4 {
        return None;
    }
    let heights: Vec<f64> = points.iter().map(|point| frame.height(*point)).collect();
    let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = high - low;
    if span.is_nan() || span <= 1e-8 {
        return None;
    }
    let eps = span * 1e-6;
    // 0: on the low parallel, 1: on the high one, 2: on a seam in between.
    let class: Vec<u8> = heights
        .iter()
        .map(|height| {
            if (height - low).abs() <= eps {
                0
            } else if (height - high).abs() <= eps {
                1
            } else {
                2
            }
        })
        .collect();
    let start =
        (0..count).find(|&index| class[index] == 0 && class[(index + count - 1) % count] != 0)?;
    let mut index = start;
    let take_run = |wanted: u8, index: &mut usize| {
        let mut run = Vec::new();
        while class[*index % count] == wanted && run.len() < count {
            run.push(points[*index % count]);
            *index += 1;
        }
        run
    };
    let low_run = take_run(0, &mut index);
    while class[index % count] == 2 && index - start < count {
        index += 1;
    }
    let high_run = take_run(1, &mut index);
    while class[index % count] == 2 && index - start < count {
        index += 1;
    }
    // One low run and one high run must account for the whole loop.
    (index - start == count && low_run.len() >= 2 && high_run.len() >= 2)
        .then_some((low_run, high_run))
}

fn facet_cone(
    cone: &SatConeSurface<'_>,
    loops: &[Vec<Vector3>],
    sense: Sense,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    let frame = ConeFrame::from_surface(cone, place);
    let tolerance = if place.explicit_tolerance {
        tolerance
    } else {
        tolerance.min(frame.major.length().max(frame.minor.length()) * 0.001)
    };
    let mut rings = Vec::new();
    let mut apices = Vec::new();
    for loop_ in loops {
        if loop_.len() >= 3 && !collapsed(loop_) {
            rings.push(loop_.clone());
        } else if let Some(point) = loop_.first() {
            apices.push(*point);
        }
    }
    let flip = sense == Sense::Reversed;
    if rings.len() == 1 && apices.len() == 1 {
        let ring = close_ring(rings[0].clone());
        push_fan(&ring, apices[0], &frame, flip, tess);
    } else if rings.len() >= 2 {
        // A periodic band (two end rings that each wind once around the axis)
        // with trim holes in its side cannot be ruled between two rings: the
        // remaining loops are holes, not a second boundary. Such a face is the
        // side of a tee's run (two end circles plus the branch intersection
        // loop); ruling ring 0 to ring 1 flared it into a funnel and ignored
        // the hole. Cut the band open along a seam that misses the holes and
        // triangulate the strip with its holes in (angle, height) space.
        let trimmed = rings.len() > 2
            && apices.is_empty()
            && facet_trimmed_cone_band(&frame, &rings, sense, tolerance, tess);
        if !trimmed {
            push_ruled(&rings[0], &rings[1], &frame, flip, tess);
        }
    } else if rings.len() == 1 {
        let height_min = rings[0]
            .iter()
            .map(|point| frame.height(*point))
            .fold(f64::INFINITY, f64::min);
        let height_max = rings[0]
            .iter()
            .map(|point| frame.height(*point))
            .fold(f64::NEG_INFINITY, f64::max);
        if height_max - height_min <= 1e-8 {
            let normal = unit(frame.major.cross(&frame.minor)).unwrap_or(Vector3::UNIT_Z);
            let normal = oriented(normal, sense);
            let (triangles, normals) = triangulate_plane(&rings, normal);
            tess.triangles.extend(triangles);
            tess.normals.extend(normals);
        } else if let Some((low, high)) = split_seamed_loop(&rings[0], &frame) {
            // Two parallels joined by rulings: the same ruled band as a
            // two-ring face, spaced by the boundary's chord sampling.
            push_ruled(&low, &high, &frame, flip, tess);
        } else {
            if let Some((triangles, normals)) =
                triangulate_cone_loop(&rings[0], &frame, flip, tolerance)
            {
                tess.triangles.extend(triangles);
                tess.normals.extend(normals);
            }
        }
    }
    push_cone_isolines(&frame, &rings, tolerance, tess);
}

/// Facet a cone or cylinder face that is a periodic band with trim holes.
///
/// The three-loop cone faces of an extruded/boolean tee are of this shape: two
/// end circles, each winding once about the axis, and a third loop that is the
/// intersection with the branch. Ruling the first two rings together leaves the
/// hole open and flares the band across the missing end (a funnel). Here every
/// loop is decoded into `(angle, height)` surface parameters, the two winding
/// loops are opened at a common seam that misses the holes, and the resulting
/// parameter strip is triangulated with its holes, refined on the true surface.
///
/// Returns `false` when the loops are not that shape; the caller then keeps the
/// previous two-ring ruling.
fn facet_trimmed_cone_band(
    frame: &ConeFrame,
    loops: &[Vec<Vector3>],
    sense: Sense,
    tolerance: f64,
    tess: &mut Tessellation,
) -> bool {
    if loops.len() < 3 {
        return false;
    }
    let mut parameters = Vec::with_capacity(loops.len());
    let mut boundaries = Vec::with_capacity(loops.len());
    let mut windings = Vec::with_capacity(loops.len());
    for ring in loops {
        if ring.len() < 3 {
            return false;
        }
        let mut uv = Vec::with_capacity(ring.len());
        for &point in ring {
            let angle = frame.angle(point);
            let height = frame.height(point);
            let angle = match uv.last() {
                Some(&(previous, _)) => unwrap_angle(angle, previous),
                None => angle,
            };
            uv.push((angle, height));
        }
        let first = uv[0];
        let last = *uv.last().unwrap();
        // Net angle travelled once round the loop: a full circle winds by TAU.
        let winding = unwrap_angle(first.0, last.0) - first.0;
        parameters.push(uv);
        boundaries.push(ring.clone());
        windings.push(winding);
    }
    let winding_bands = (0..parameters.len())
        .filter(|&index| windings[index].abs() > PI)
        .collect::<Vec<_>>();
    if winding_bands.len() != 2 {
        return false;
    }
    let holes = (0..parameters.len())
        .filter(|index| !winding_bands.contains(index))
        .collect::<Vec<_>>();
    if holes.is_empty() {
        // A plain two-ring band is `push_ruled`'s job.
        return false;
    }
    let mean_height = |index: usize| {
        parameters[index]
            .iter()
            .map(|point| point.1)
            .sum::<f64>()
            / parameters[index].len() as f64
    };
    // The two winding rings are the open ends; order them by height so the
    // cut strip runs from the low end to the high end.
    let (low_band, high_band) = if mean_height(winding_bands[0]) <= mean_height(winding_bands[1]) {
        (winding_bands[0], winding_bands[1])
    } else {
        (winding_bands[1], winding_bands[0])
    };
    let low = mean_height(low_band);
    let high = mean_height(high_band);
    if !(high - low).is_finite() || high - low <= 1e-9 {
        return false;
    }
    // Every hole must sit strictly between the two ends.
    for &index in &holes {
        if parameters[index]
            .iter()
            .any(|point| point.1 <= low + 1e-9 || point.1 >= high - 1e-9)
        {
            return false;
        }
    }
    // Find a seam angle that misses every hole. The holes are shifted by whole
    // turns (they do not wind), so every 32nd starting angle is tried.
    let base = parameters[low_band][0].0;
    let placed = (0..32).find_map(|step| {
        let start = base + TAU * step as f64 / 32.0;
        let mut placed = Vec::with_capacity(holes.len());
        for &index in &holes {
            let ring = &parameters[index];
            let mean = ring.iter().map(|point| point.0).sum::<f64>() / ring.len() as f64;
            let shift = ((start + PI - mean) / TAU).round() * TAU;
            let moved = ring
                .iter()
                .map(|&(u, v)| (u + shift, v))
                .collect::<Vec<_>>();
            if moved
                .iter()
                .any(|point| point.0 <= start + 1e-9 || point.0 >= start + TAU - 1e-9)
            {
                return None;
            }
            placed.push((index, moved));
        }
        Some((start, placed))
    });
    let Some((start, placed)) = placed else {
        return false;
    };
    let left = periodic_parameter_ring(&parameters[low_band], &boundaries[low_band], start);
    let right = periodic_parameter_ring(&parameters[high_band], &boundaries[high_band], start);
    // The two seam cuts at u = start and u = start + TAU are rulings of the
    // cone, so the open strip closes with straight parameter edges.
    let outer = left
        .iter()
        .copied()
        .chain(right.iter().rev().copied())
        .collect::<Vec<_>>();
    let mut strip = vec![outer.iter().map(|&(u, v, _)| (u, v)).collect::<Vec<_>>()];
    let mut sources = vec![outer
        .iter()
        .map(|&(_, _, point)| point)
        .collect::<Vec<_>>()];
    for (index, ring) in &placed {
        strip.push(ring.clone());
        sources.push(boundaries[*index].clone());
    }
    // Angle is a length once multiplied by the surface radius, so earcut sees
    // the strip in comparable units.
    let mid = (low + high) * 0.5;
    let radius_scale = (frame
        .major
        .length()
        .max(frame.minor.length())
        * frame.scale_at(mid).abs())
    .max(1e-6);
    let scaled = strip
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|&(u, v)| (u * radius_scale, v))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let surface = |a: f64, b: f64| frame.point_at(a / radius_scale, b);
    let Some((uv, indices, sampled)) =
        triangulate_parameters(&scaled, surface, tolerance, Some(&sources))
    else {
        return false;
    };
    if indices.is_empty() {
        return false;
    }
    let flip = sense == Sense::Reversed;
    for triangle in indices {
        let corners = triangle.map(|index| {
            let (u, v) = uv[index];
            let angle = u / radius_scale;
            (
                angle,
                v,
                sampled[index].unwrap_or_else(|| frame.point_at(angle, v)),
            )
        });
        let normals = corners.map(|(_, _, point)| frame.normal_at(point, flip));
        push_triangle(
            tess,
            corners[0].2,
            corners[1].2,
            corners[2].2,
            normals[0],
            normals[1],
            normals[2],
        );
    }
    true
}

fn push_fan(
    ring: &[Vector3],
    apex: Vector3,
    frame: &ConeFrame,
    flip: bool,
    tess: &mut Tessellation,
) {
    for pair in ring.windows(2) {
        if (pair[1] - pair[0]).length_squared() <= 1e-16 {
            continue;
        }
        tess.triangles.extend([apex, pair[0], pair[1]]);
        tess.normals.extend([
            frame.normal_at(apex, flip),
            frame.normal_at(pair[0], flip),
            frame.normal_at(pair[1], flip),
        ]);
    }
}

fn push_ruled(
    first: &[Vector3],
    second: &[Vector3],
    frame: &ConeFrame,
    flip: bool,
    tess: &mut Tessellation,
) {
    let left = angled_ring(first, frame);
    let mut right = angled_ring(second, frame);
    if left.len() < 2 || right.len() < 2 {
        return;
    }
    let (left, right) = if closed_angular_ring(&left) && closed_angular_ring(&right) {
        let start = left[0].0;
        (
            rotate_angular_ring(&left, start),
            rotate_angular_ring(&right, start),
        )
    } else {
        let left_mid = 0.5 * (left[0].0 + left.last().unwrap().0);
        let right_mid = 0.5 * (right[0].0 + right.last().unwrap().0);
        let shift = ((left_mid - right_mid) / TAU).round() * TAU;
        if shift != 0.0 {
            for (angle, _) in &mut right {
                *angle += shift;
            }
        }
        (left, right)
    };
    let mut i = 0;
    let mut j = 0;
    while i + 1 < left.len() || j + 1 < right.len() {
        let advance_left = if i + 1 >= left.len() {
            false
        } else if j + 1 >= right.len() {
            true
        } else {
            left[i + 1].0 <= right[j + 1].0
        };
        let triangle = if advance_left {
            let triangle = [left[i].1, left[i + 1].1, right[j].1];
            i += 1;
            triangle
        } else {
            let triangle = [left[i].1, right[j + 1].1, right[j].1];
            j += 1;
            triangle
        };
        let [a, b, c] = triangle;
        if triangle_area(&a, &b, &c) <= 1e-14 {
            continue;
        }
        tess.triangles.extend([a, b, c]);
        tess.normals.extend([
            frame.normal_at(a, flip),
            frame.normal_at(b, flip),
            frame.normal_at(c, flip),
        ]);
    }
}

fn push_cone_isolines(
    frame: &ConeFrame,
    rings: &[Vec<Vector3>],
    _tolerance: f64,
    tess: &mut Tessellation,
) {
    if rings.is_empty() {
        return;
    }
    let mut heights: Vec<f64> = rings
        .iter()
        .filter_map(|ring| ring.first().map(|point| frame.height(*point)))
        .collect();
    heights.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    heights.dedup_by(|left, right| (*left - *right).abs() <= 1e-8);
    if heights.len() >= 2 {
        let low = heights[0];
        let high = *heights.last().unwrap();
        for step in 1..4 {
            let height = low + (high - low) * (step as f64 / 4.0);
            tess.isoline_curves.push(frame.circle_curve(height));
        }
        for step in 0..4 {
            let angle = TAU * (step as f64 / 4.0);
            let start = frame.point_at(angle, low);
            let end = frame.point_at(angle, high);
            tess.isolines.push(vec![start, end]);
        }
    }
}

struct ConeFrame {
    center: Vector3,
    axis: Vector3,
    major: Vector3,
    minor: Vector3,
    sin_half: f64,
    cos_half: f64,
    radius: f64,
}

impl ConeFrame {
    fn from_surface(cone: &SatConeSurface<'_>, place: &Placement) -> Self {
        let local_axis = unit(vec3(cone.axis())).unwrap_or(Vector3::UNIT_Z);
        let major = vec3(cone.major_axis());
        let major = major - local_axis * major.dot(&local_axis);
        let major = if major.length_squared() <= 1e-18 {
            plane_axis(local_axis) * cone.radius().abs().max(1e-6)
        } else {
            major
        };
        let ratio = if cone.ratio().abs() <= 1e-12 {
            1.0
        } else {
            cone.ratio()
        };
        let radius = major.length().max(1e-9);
        let minor = local_axis.cross(&major) * ratio;
        Self {
            center: place.point(vec3(cone.center())),
            axis: place.linear * local_axis,
            major: place.linear * major,
            minor: place.linear * minor,
            sin_half: cone.sin_half_angle(),
            cos_half: cone.cos_half_angle(),
            radius,
        }
    }

    fn height(&self, point: Vector3) -> f64 {
        // The transformed axis need not be perpendicular to the ellipse
        // plane after shear. Its dual recovers the original local height.
        let plane = self.major.cross(&self.minor);
        let denominator = self.axis.dot(&plane);
        if denominator.abs() <= 1e-18 {
            return 0.0;
        }
        (point - self.center).dot(&plane) / denominator
    }

    fn angle(&self, point: Vector3) -> f64 {
        let radial = point - self.center - self.axis * self.height(point);
        let major_norm = self.major.length_squared();
        let minor_norm = self.minor.length_squared();
        let cross = self.major.dot(&self.minor);
        let determinant = major_norm * minor_norm - cross * cross;
        if determinant <= 1e-18 {
            return radial.dot(&self.minor).atan2(radial.dot(&self.major));
        }
        let major_component =
            (radial.dot(&self.major) * minor_norm - radial.dot(&self.minor) * cross) / determinant;
        let minor_component =
            (radial.dot(&self.minor) * major_norm - radial.dot(&self.major) * cross) / determinant;
        minor_component.atan2(major_component)
    }

    fn scale_at(&self, height: f64) -> f64 {
        let cosine = if self.cos_half.abs() <= 1e-12 {
            1.0
        } else {
            self.cos_half
        };
        1.0 + height * self.sin_half / (cosine * self.radius)
    }

    fn point_at(&self, angle: f64, height: f64) -> Vector3 {
        let scale = self.scale_at(height);
        self.center
            + self.axis * height
            + (self.major * angle.cos() + self.minor * angle.sin()) * scale
    }

    fn normal_at(&self, point: Vector3, flip: bool) -> Vector3 {
        // A cone/cylinder record can carry cos(half_angle) = -1: the same
        // geometry with the opposite surface orientation (BricsCAD emits this
        // for bore walls whose normals point towards the hole axis).
        let orientation = if self.cos_half < 0.0 { -1.0 } else { 1.0 };
        let height = self.height(point);
        let angle = self.angle(point);
        let scale = self.scale_at(height);
        let radial = self.major * angle.cos() + self.minor * angle.sin();
        let tangent_angle = (self.major * -angle.sin() + self.minor * angle.cos()) * scale;
        let cosine = if self.cos_half.abs() <= 1e-12 {
            1.0
        } else {
            self.cos_half
        };
        let tangent_height = self.axis + radial * (self.sin_half / (cosine * self.radius));
        let mut normal = unit(tangent_angle.cross(&tangent_height))
            .unwrap_or(unit(radial).unwrap_or(Vector3::UNIT_X));
        if self.major.cross(&self.minor).dot(&self.axis) < 0.0 {
            normal = normal * -1.0;
        }
        normal = normal * orientation;
        if flip {
            normal = normal * -1.0;
        }
        normal
    }

    fn circle_curve(&self, height: f64) -> super::scene::Curve {
        let scale = self.scale_at(height);
        super::scene::Curve::Elliptic {
            center: self.center + self.axis * height,
            u: self.major * scale,
            v: self.minor * scale,
            start: 0.0,
            sweep: TAU,
        }
    }
}

fn angled_ring(points: &[Vector3], frame: &ConeFrame) -> Vec<(f64, Vector3)> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut samples = Vec::with_capacity(points.len() + 1);
    let mut previous = frame.angle(points[0]);
    samples.push((previous, points[0]));
    for point in points.iter().skip(1) {
        let mut angle = frame.angle(*point);
        while angle < previous - PI {
            angle += TAU;
        }
        while angle > previous + PI {
            angle -= TAU;
        }
        previous = angle;
        samples.push((angle, *point));
    }
    if samples.len() >= 3 {
        let span = samples.last().unwrap().0 - samples[0].0;
        if span < 0.0 {
            samples.reverse();
        }
        let span = samples.last().unwrap().0 - samples[0].0;
        if span > TAU * 0.75 && (samples[0].1 - samples.last().unwrap().1).length_squared() > 1e-16
        {
            let first = samples[0];
            samples.push((first.0 + TAU, first.1));
        }
    }
    samples
}

fn closed_angular_ring(ring: &[(f64, Vector3)]) -> bool {
    ring.len() >= 4
        && ring.last().unwrap().0 - ring[0].0 > TAU * 0.75
        && (ring[0].1 - ring.last().unwrap().1).length_squared() <= 1e-16
}

fn rotate_angular_ring(ring: &[(f64, Vector3)], start: f64) -> Vec<(f64, Vector3)> {
    let end = start + TAU;
    let point_at = |angle: f64| {
        let first = ring[0].0;
        let angle = first + (angle - first).rem_euclid(TAU);
        for pair in ring.windows(2) {
            if angle <= pair[1].0 {
                let span = pair[1].0 - pair[0].0;
                let t = if span.abs() <= 1e-12 {
                    0.0
                } else {
                    ((angle - pair[0].0) / span).clamp(0.0, 1.0)
                };
                return pair[0].1 + (pair[1].1 - pair[0].1) * t;
            }
        }
        ring.last().unwrap().1
    };
    let start_point = point_at(start);
    let mut rotated = vec![(start, start_point)];
    for (angle, point) in ring {
        let turns = ((start - angle) / TAU).ceil();
        let angle = *angle + turns * TAU;
        if angle > start + 1e-8 && angle < end - 1e-8 {
            rotated.push((angle, *point));
        }
    }
    rotated.sort_by(|a, b| a.0.total_cmp(&b.0));
    rotated.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-10);
    rotated.push((end, start_point));
    rotated
}

fn close_ring(mut points: Vec<Vector3>) -> Vec<Vector3> {
    if points.len() >= 2 && (points[0] - *points.last().unwrap()).length_squared() > 1e-16 {
        points.push(points[0]);
    }
    points
}

fn collapsed(points: &[Vector3]) -> bool {
    let Some(origin) = points.first() else {
        return true;
    };
    points
        .iter()
        .all(|point| (*point - *origin).length_squared() <= 1e-12)
}

fn facet_sphere(
    sphere: &SatSphereSurface<'_>,
    sense: Sense,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    let local_center = vec3(sphere.center());
    let center = place.point(local_center);
    let radius = sphere.radius().abs();
    let pole = unit(vec3(sphere.pole())).unwrap_or(Vector3::UNIT_Z);
    let u_direction = vec3(sphere.u_direction());
    let east =
        unit(u_direction - pole * u_direction.dot(&pole)).unwrap_or_else(|| plane_axis(pole));
    let north = unit(pole.cross(&east)).unwrap_or(Vector3::UNIT_Y);
    let flip = sense == Sense::Reversed;
    let placement_stretch = place
        .linear
        .m
        .iter()
        .flatten()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt();
    let tolerance = if place.explicit_tolerance {
        tolerance
    } else {
        tolerance.min(radius * placement_stretch * 0.001)
    };
    let step = chord_step(radius * placement_stretch, tolerance);
    let columns = (TAU / step).ceil().max(8.0) as usize;
    let rows = (PI / step).ceil().max(4.0) as usize;
    let direction_at = |row: usize, column: usize| -> Vector3 {
        let v = PI * (row as f64 / rows as f64);
        let u = TAU * (column as f64 / columns as f64);
        east * (v.sin() * u.cos()) + north * (v.sin() * u.sin()) + pole * v.cos()
    };
    let point_at = |row, column| place.point(local_center + direction_at(row, column) * radius);
    let normal_at = |direction: Vector3| {
        let mut normal = place.normal(direction);
        if flip {
            normal = normal * -1.0;
        }
        normal
    };
    for column in 0..columns {
        let south = place.point(local_center + pole * radius);
        let a = point_at(1, column);
        let b = point_at(1, column + 1);
        push_triangle(
            tess,
            south,
            b,
            a,
            normal_at(pole),
            normal_at(direction_at(1, column + 1)),
            normal_at(direction_at(1, column)),
        );
        let north_pole = place.point(local_center - pole * radius);
        let c = point_at(rows - 1, column);
        let d = point_at(rows - 1, column + 1);
        push_triangle(
            tess,
            north_pole,
            c,
            d,
            normal_at(-pole),
            normal_at(direction_at(rows - 1, column)),
            normal_at(direction_at(rows - 1, column + 1)),
        );
    }
    for row in 1..rows.saturating_sub(1) {
        for column in 0..columns {
            let a = point_at(row, column);
            let b = point_at(row, column + 1);
            let c = point_at(row + 1, column + 1);
            let d = point_at(row + 1, column);
            let na = normal_at(direction_at(row, column));
            let nb = normal_at(direction_at(row, column + 1));
            let nc = normal_at(direction_at(row + 1, column + 1));
            let nd = normal_at(direction_at(row + 1, column));
            push_triangle(tess, a, b, c, na, nb, nc);
            push_triangle(tess, a, c, d, na, nc, nd);
        }
    }
    for step in 0..4 {
        let u = TAU * (step as f64 / 4.0);
        tess.isoline_curves.push(super::scene::Curve::Elliptic {
            center,
            u: place.linear * (pole * radius),
            v: place.linear * ((east * u.cos() + north * u.sin()) * radius),
            start: 0.0,
            sweep: PI,
        });
    }
    for step in 1..4 {
        let v = PI * (step as f64 / 4.0);
        let radial = v.sin() * radius;
        tess.isoline_curves.push(super::scene::Curve::Elliptic {
            center: place.point(local_center + pole * (v.cos() * radius)),
            u: place.linear * (east * radial),
            v: place.linear * (north * radial),
            start: 0.0,
            sweep: TAU,
        });
    }
    if let Some(scale) = place.similarity_scale() {
        tess.surface = Some(super::scene::CurvedSurface::Sphere {
            center,
            radius: radius * scale,
            flip,
        });
    }
}

fn facet_trimmed_sphere(
    sphere: &SatSphereSurface<'_>,
    loops: &[Vec<Vector3>],
    sense: Sense,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    let Some(inverse) = place.linear.inverse() else {
        return;
    };
    let center = vec3(sphere.center());
    let radius = sphere.radius().abs();
    if radius <= 1e-12 {
        return;
    }
    let stretch = place
        .linear
        .m
        .iter()
        .map(|row| row.iter().map(|value| value * value).sum::<f64>().sqrt())
        .fold(0.0_f64, f64::max);
    let tolerance = if place.explicit_tolerance {
        tolerance
    } else {
        tolerance.min(radius * stretch * 0.001)
    };

    // A stereographic chart centered on the trim avoids the sphere's
    // longitude seam and remains regular at either original pole.
    let mut radial_loops = Vec::new();
    let mut boundaries = Vec::new();
    let mut directions = Vec::new();
    for ring in loops.iter().filter(|ring| ring.len() >= 3) {
        let local = ring
            .iter()
            .map(|point| inverse * (*point - place.translation))
            .collect::<Vec<_>>();
        let radial = local
            .iter()
            .map(|point| unit(*point - center).unwrap_or(Vector3::UNIT_Z))
            .collect::<Vec<_>>();
        directions.extend(radial.iter().copied());
        radial_loops.push(radial);
        boundaries.push(ring.clone());
    }
    if radial_loops.is_empty() {
        return;
    }
    let mut chart_pole = directions
        .iter()
        .copied()
        .fold(Vector3::ZERO, |sum, direction| sum + direction);
    if chart_pole.length_squared() <= 1e-18 {
        chart_pole = vec3(sphere.pole());
    }
    let clearance = |axis: Vector3| {
        directions
            .iter()
            .map(|p| 1.0 + p.dot(&axis))
            .fold(f64::INFINITY, f64::min)
    };
    // The negative axis of an oriented circular trim lies on its removed
    // side, including circular holes. Put the chart singularity there so a
    // large cap cannot be mistaken for its bounded, smaller complement.
    // ACIS orients loops about the face normal, so a reversed face's trims
    // run the other way about the sphere's outward direction. (The rings are
    // in the body's own frame, where the loops were written.)
    let circular_axes = radial_loops.iter().filter_map(|ring| {
        let axis = oriented(unit(newell(ring))?, sense);
        let height = ring[0].dot(&axis);
        ring.iter()
            .all(|p| (p.dot(&axis) - height).abs() < 1e-8)
            .then_some(axis)
    });
    if let Some(axis) = circular_axes.max_by(|&a, &b| clearance(a).total_cmp(&clearance(b))) {
        chart_pole = axis;
    }
    let mut chart_pole = unit(chart_pole).unwrap_or(Vector3::UNIT_Z);
    if clearance(chart_pole) < 1e-6 {
        // Move the chart singularity off a sampled trim before projection.
        chart_pole = [
            Vector3::UNIT_X,
            -Vector3::UNIT_X,
            Vector3::UNIT_Y,
            -Vector3::UNIT_Y,
            Vector3::UNIT_Z,
            -Vector3::UNIT_Z,
        ]
        .into_iter()
        .max_by(|&a, &b| clearance(a).total_cmp(&clearance(b)))
        .unwrap();
    }
    let chart_east = vec3(sphere.u_direction());
    let chart_east = chart_east - chart_pole * chart_east.dot(&chart_pole);
    let chart_east = unit(chart_east).unwrap_or_else(|| plane_axis(chart_pole));
    let chart_north = unit(chart_pole.cross(&chart_east)).unwrap_or(Vector3::UNIT_Y);
    let mut parameters = Vec::with_capacity(radial_loops.len());
    for radial in radial_loops {
        let mut ring = Vec::with_capacity(radial.len());
        for direction in radial {
            let denominator = 1.0 + direction.dot(&chart_pole);
            if denominator <= 1e-8 {
                return;
            }
            ring.push((
                direction.dot(&chart_east) / denominator,
                direction.dot(&chart_north) / denominator,
            ));
        }
        parameters.push(ring);
    }
    let direction_at = |u: f64, v: f64| {
        let denominator = 1.0 + u * u + v * v;
        (chart_east * (2.0 * u) + chart_north * (2.0 * v) + chart_pole * (1.0 - u * u - v * v))
            / denominator
    };
    let point_at = |u, v| place.point(center + direction_at(u, v) * radius);
    let normal_at = |u, v| place.normal(oriented(direction_at(u, v), sense));
    for group in parameter_regions(&parameters) {
        let rings = group
            .iter()
            .map(|&index| parameters[index].clone())
            .collect::<Vec<_>>();
        let source_rings = group
            .iter()
            .map(|&index| boundaries[index].clone())
            .collect::<Vec<_>>();
        let Some((parameters, indices, sources)) =
            triangulate_parameters(&rings, point_at, tolerance, Some(&source_rings))
        else {
            continue;
        };
        for triangle in indices {
            let points = triangle.map(|index| {
                let (u, v) = parameters[index];
                sources[index].unwrap_or_else(|| point_at(u, v))
            });
            let normals = triangle.map(|index| {
                let (u, v) = parameters[index];
                normal_at(u, v)
            });
            push_triangle(
                tess, points[0], points[1], points[2], normals[0], normals[1], normals[2],
            );
        }
    }
}

/// Group each exterior with its immediate holes, regardless of loop order.
/// Disjoint exteriors and islands nested inside holes form separate regions.
fn parameter_regions(loops: &[Vec<(f64, f64)>]) -> Vec<Vec<usize>> {
    let areas = loops
        .iter()
        .map(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .take(ring.len())
                .map(|(&(u0, v0), &(u1, v1))| u0 * v1 - u1 * v0)
                .sum::<f64>()
                .abs()
        })
        .collect::<Vec<_>>();
    let contains = |ring: &[(f64, f64)], point: (f64, f64)| {
        let mut inside = false;
        for (&a, &b) in ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .take(ring.len())
        {
            if (a.1 > point.1) != (b.1 > point.1)
                && point.0 < (b.0 - a.0) * (point.1 - a.1) / (b.1 - a.1) + a.0
            {
                inside = !inside;
            }
        }
        inside
    };
    let parents = loops
        .iter()
        .enumerate()
        .map(|(index, ring)| {
            (0..loops.len())
                .filter(|&other| areas[other] > areas[index] && contains(&loops[other], ring[0]))
                .min_by(|&a, &b| areas[a].total_cmp(&areas[b]))
        })
        .collect::<Vec<_>>();
    let depths = (0..loops.len())
        .map(|index| {
            let mut depth = 0;
            let mut parent = parents[index];
            while let Some(index) = parent {
                depth += 1;
                parent = parents[index];
            }
            depth
        })
        .collect::<Vec<_>>();
    (0..loops.len())
        .filter(|&index| depths[index] % 2 == 0)
        .map(|index| {
            std::iter::once(index)
                .chain((0..loops.len()).filter(|&child| parents[child] == Some(index)))
                .collect()
        })
        .collect()
}

fn facet_torus(
    torus: &SatTorusSurface<'_>,
    sense: Sense,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    let center = place.point(vec3(torus.center()));
    let normal = unit(place.normal(vec3(torus.normal()))).unwrap_or(Vector3::UNIT_Z);
    let east = unit(place.normal(vec3(torus.u_direction()))).unwrap_or(plane_axis(normal));
    let north = unit(normal.cross(&east)).unwrap_or(Vector3::UNIT_Y);
    let major = torus.major_radius().abs().max(1e-9);
    let minor = torus.minor_radius().abs().max(1e-9);
    // ACIS stores a signed minor radius; a negative value is the same tube
    // traversed with the opposite surface normal. The sampled geometry is
    // unchanged, but the analytic normal must follow the stored sign.
    let minor_sign = if torus.minor_radius() < 0.0 { -1.0 } else { 1.0 };
    let major = (place.point(vec3(torus.center()) + east * major) - center).length();
    let minor = (place.point(vec3(torus.center()) + normal * minor) - center).length();
    let flip = sense == Sense::Reversed;
    let columns = (TAU / chord_step(major + minor, tolerance)).ceil().max(8.0) as usize;
    let rows = (TAU / chord_step(minor, tolerance)).ceil().max(8.0) as usize;
    let point_at = |row: usize, column: usize| -> Vector3 {
        let u = TAU * (column as f64 / columns as f64);
        let v = TAU * (row as f64 / rows as f64);
        let tube = east * u.cos() + north * u.sin();
        center + tube * (major + minor * v.cos()) + normal * (minor * v.sin())
    };
    let normal_at = |row: usize, column: usize| {
        let u = TAU * (column as f64 / columns as f64);
        let v = TAU * (row as f64 / rows as f64);
        let tube = east * u.cos() + north * u.sin();
        let mut normal = unit(tube * v.cos() + normal * v.sin()).unwrap_or(tube);
        normal = normal * minor_sign;
        if flip {
            normal = normal * -1.0;
        }
        normal
    };
    for row in 0..rows {
        for column in 0..columns {
            let a = point_at(row, column);
            let b = point_at(row, column + 1);
            let c = point_at(row + 1, column + 1);
            let d = point_at(row + 1, column);
            push_triangle(
                tess,
                a,
                b,
                c,
                normal_at(row, column),
                normal_at(row, column + 1),
                normal_at(row + 1, column + 1),
            );
            push_triangle(
                tess,
                a,
                c,
                d,
                normal_at(row, column),
                normal_at(row + 1, column + 1),
                normal_at(row + 1, column),
            );
        }
    }
    // Parameter lines on a torus are exact circles. Emit them as analytic
    // elliptic curves instead of sampled polylines so wireframe views use the
    // same GPU curve pipeline as the rest of the solid edges.
    for step in 0..4 {
        let v = TAU * (step as f64 / 4.0);
        let radius = major + minor * v.cos();
        tess.isoline_curves.push(super::scene::Curve::Elliptic {
            center: center + normal * (minor * v.sin()),
            u: east * radius,
            v: north * radius,
            start: 0.0,
            sweep: TAU,
        });
        let u = TAU * (step as f64 / 4.0);
        let tube = east * u.cos() + north * u.sin();
        tess.isoline_curves.push(super::scene::Curve::Elliptic {
            center: center + tube * major,
            u: tube * minor,
            v: normal * minor,
            start: 0.0,
            sweep: TAU,
        });
    }
    if place.similarity_scale().is_some() {
        tess.surface = Some(super::scene::CurvedSurface::Torus {
            center,
            axis: normal,
            east,
            north,
            major,
            minor,
            flip,
        });
    }
}

/// A fillet can cross either periodic seam, or wrap all the way around the
/// torus between two closed boundary rings. Unwrap its trims before earcut,
/// then evaluate the refined triangles on the actual curved surface.
fn facet_trimmed_torus(
    torus: &SatTorusSurface<'_>,
    loops: &[Vec<Vector3>],
    sense: Sense,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    let Some(inverse) = place.linear.inverse() else {
        return;
    };
    let center = vec3(torus.center());
    let axis = unit(vec3(torus.normal())).unwrap_or(Vector3::UNIT_Z);
    let east = vec3(torus.u_direction());
    let east = unit(east - axis * east.dot(&axis)).unwrap_or(plane_axis(axis));
    let north = axis.cross(&east);
    let major = torus.major_radius().abs();
    let minor = torus.minor_radius().abs();
    // A negative stored minor radius traverses the same tube with the
    // opposite surface normal; the sampled geometry stays identical.
    let minor_sign = if torus.minor_radius() < 0.0 { -1.0 } else { 1.0 };
    let stretch = place
        .linear
        .m
        .iter()
        .map(|row| row.iter().map(|value| value * value).sum::<f64>().sqrt())
        .fold(0.0_f64, f64::max);
    let tolerance = if place.explicit_tolerance {
        tolerance
    } else {
        tolerance.min((minor * stretch * 0.002).max(1e-4))
    };
    let point_at = |u: f64, v: f64| {
        let radial = east * u.cos() + north * u.sin();
        place.point(center + radial * (major + minor * v.cos()) + axis * (minor * v.sin()))
    };
    let normal_at = |u: f64, v: f64| {
        let radial = east * u.cos() + north * u.sin();
        place.normal(oriented(
            (radial * v.cos() + axis * v.sin()) * minor_sign,
            sense,
        ))
    };
    let mut emit = |vertices: [(f64, f64, Vector3); 3]| {
        let uv = vertices.map(|(u, v, _)| (u, v));
        let [a, b, c] = vertices.map(|(_, _, point)| point);
        let [na, nb, nc] = uv.map(|(u, v)| normal_at(u, v));
        push_triangle(tess, a, b, c, na, nb, nc);
    };
    let mut parameters = Vec::new();
    let mut boundaries = Vec::new();
    let mut windings = Vec::new();
    for ring in loops.iter().filter(|ring| ring.len() >= 3) {
        let mut uv = Vec::<(f64, f64)>::with_capacity(ring.len());
        for &point in ring {
            let local = inverse * (point - place.translation) - center;
            let x = local.dot(&east);
            let y = local.dot(&north);
            let u = y.atan2(x);
            let v = local.dot(&axis).atan2(x.hypot(y) - major);
            let point = if let Some(&(previous_u, previous_v)) = uv.last() {
                (unwrap_angle(u, previous_u), unwrap_angle(v, previous_v))
            } else {
                (u, v)
            };
            uv.push(point);
        }
        let first = uv[0];
        let last = *uv.last().unwrap();
        windings.push((
            unwrap_angle(first.0, last.0) - first.0,
            unwrap_angle(first.1, last.1) - first.1,
        ));
        parameters.push(uv);
        boundaries.push(ring.clone());
    }
    if parameters.is_empty() {
        return;
    }
    if windings.iter().any(|&(u, v)| u.abs() > PI || v.abs() > PI) {
        // A periodic band has two winding trims. Join them on a grid instead
        // of earcutting long, thin triangles across a full revolution.
        let winds = |w: (f64, f64)| w.0.abs() > PI || w.1.abs() > PI;
        let bands = (0..parameters.len())
            .filter(|&index| winds(windings[index]))
            .collect::<Vec<_>>();
        if bands.len() != 2 {
            return;
        }
        if parameters.len() > 2 {
            // Holes in the band: cut it open along a seam that misses them
            // and triangulate the strip with its holes.
            let swap = windings[bands[0]].1.abs() > PI;
            let order = |(u, v): (f64, f64)| if swap { (v, u) } else { (u, v) };
            let rings = parameters
                .iter()
                .map(|ring| ring.iter().map(|&p| order(p)).collect::<Vec<_>>())
                .collect::<Vec<_>>();
            let holes = (0..rings.len())
                .filter(|index| !bands.contains(index))
                .collect::<Vec<_>>();
            let base = rings[bands[0]][0].0;
            let placed = (0..32).find_map(|step| {
                let start = base + TAU * step as f64 / 32.0;
                let mut placed = Vec::new();
                for &index in &holes {
                    let ring = &rings[index];
                    let mean = ring.iter().map(|p| p.0).sum::<f64>() / ring.len() as f64;
                    let shift = (start + PI - mean) / TAU;
                    let shift = shift.round() * TAU;
                    let moved = ring.iter().map(|&(u, v)| (u + shift, v)).collect::<Vec<_>>();
                    if moved.iter().any(|p| p.0 <= start + 1e-9 || p.0 >= start + TAU - 1e-9) {
                        return None;
                    }
                    placed.push(moved);
                }
                Some((start, placed))
            });
            let Some((start, placed)) = placed else {
                return;
            };
            let left = periodic_parameter_ring(&rings[bands[0]], &boundaries[bands[0]], start);
            let mut right = periodic_parameter_ring(&rings[bands[1]], &boundaries[bands[1]], start);
            let shift = ((left[0].1 - right[0].1) / TAU).round() * TAU;
            for (_, v, _) in &mut right {
                *v += shift;
            }
            let (low, high) = {
                let l = left.iter().map(|p| p.1).sum::<f64>() / left.len() as f64;
                let r = right.iter().map(|p| p.1).sum::<f64>() / right.len() as f64;
                (l.min(r), l.max(r))
            };
            // The two cut edges cross the band; boundary edges are never
            // split, so give them their own samples, the same on both sides.
            let world_radius = if swap { major } else { minor }
                * place
                    .linear
                    .m
                    .iter()
                    .flatten()
                    .map(|value| value * value)
                    .sum::<f64>()
                    .sqrt();
            let cut = |u: f64, from: f64, to: f64| {
                let step = chord_step(world_radius.max(1e-12), tolerance * 0.5);
                let count = ((to - from).abs() / step).ceil().max(1.0) as usize;
                (1..count)
                    .map(|index| {
                        let v = from + (to - from) * index as f64 / count as f64;
                        let (a, b) = order((u, v));
                        (u, v, point_at(a, b))
                    })
                    .collect::<Vec<_>>()
            };
            let (left_end, right_end) = (*left.last().unwrap(), *right.last().unwrap());
            let outer = left
                .iter()
                .copied()
                .chain(cut(start + TAU, left_end.1, right_end.1))
                .chain(right.iter().rev().copied())
                .chain(cut(start, right[0].1, left[0].1))
                .collect::<Vec<_>>();
            let mut loops = vec![outer.iter().map(|&(u, v, _)| (u, v)).collect::<Vec<_>>()];
            let mut sources = vec![outer.iter().map(|&(_, _, point)| point).collect::<Vec<_>>()];
            for (ring, &index) in placed.into_iter().zip(&holes) {
                let mean = ring.iter().map(|p| p.1).sum::<f64>() / ring.len() as f64;
                let shift = (((low + high) * 0.5 - mean) / TAU).round() * TAU;
                loops.push(ring.into_iter().map(|(u, v)| (u, v + shift)).collect());
                sources.push(boundaries[index].clone());
            }
            // Triangulate in lengths, not angles: a full turn round the major
            // circle against a fraction of the minor one makes earcut's ears
            // long slivers that pleat across the curvature.
            let (scale_along, scale_across) = if swap {
                (minor.max(1e-12), major.max(1e-12))
            } else {
                (major.max(1e-12), minor.max(1e-12))
            };
            let loops = loops
                .into_iter()
                .map(|ring| {
                    ring.into_iter()
                        .map(|(a, b)| (a * scale_along, b * scale_across))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            let unscale = |(a, b): (f64, f64)| order((a / scale_along, b / scale_across));
            let surface = |a: f64, b: f64| {
                let (u, v) = unscale((a, b));
                point_at(u, v)
            };
            let Some((uv, indices, points)) =
                triangulate_parameters(&loops, surface, tolerance, Some(&sources))
            else {
                return;
            };
            for triangle in indices {
                emit(triangle.map(|index| {
                    let (u, v) = unscale(uv[index]);
                    (u, v, points[index].unwrap_or_else(|| point_at(u, v)))
                }));
            }
            return;
        }
        let swap = windings[0].1.abs() > PI;
        let along = |w: (f64, f64)| if swap { w.1 } else { w.0 };
        let across = |w: (f64, f64)| if swap { w.0 } else { w.1 };
        if windings
            .iter()
            .any(|&w| along(w).abs() < PI || across(w).abs() > PI)
        {
            return;
        }
        if swap {
            for ring in &mut parameters {
                for point in ring {
                    *point = (point.1, point.0);
                }
            }
        }
        let start = parameters[0][0].0;
        let left = periodic_parameter_ring(&parameters[0], &boundaries[0], start);
        let mut right = periodic_parameter_ring(&parameters[1], &boundaries[1], start);
        let shift = ((left[0].1 - right[0].1) / TAU).round() * TAU;
        for (_, v, _) in &mut right {
            *v += shift;
        }
        // Two trim circles that both wind around the tube bound the same two
        // half-torus bands, one of which is the mirror of the other. Their
        // stored loop direction says which side carries the face: for an outer
        // boundary the material lies on the left of the loop, so the parameter
        // step between the ring pair must carry the opposite sign. Only a half
        // turn is ambiguous this way; a narrow band's trim circles leave no
        // second full band to choose, so leave those untouched.
        let winding = |ring: &Vec<(f64, f64)>| -> f64 {
            ring.iter()
                .zip(ring.iter().skip(1))
                .map(|(previous, next)| next.0 - previous.0)
                .sum()
        };
        // A reversed face turns its loops' left side, and so the band they
        // bound, to the other side of the surface's parameter plane.
        let face_sign = if sense == Sense::Reversed { -1.0 } else { 1.0 };
        let loop_sign = if winding(&parameters[0]) < 0.0 {
            -face_sign
        } else {
            face_sign
        };
        let step_between_rings = right.first().map_or(0.0, |point| point.1)
            - left.first().map_or(0.0, |point| point.1);
        let half_turn = (step_between_rings.abs() - PI).abs() < 0.25;
        if half_turn && step_between_rings.signum() == loop_sign {
            // Move the second ring to the neighbouring turn: same band width,
            // opposite side of the torus.
            let turn = -step_between_rings.signum() * TAU;
            for (_, value, _) in &mut right {
                *value += turn;
            }
        }
        let world_radius = (major + minor)
            * place
                .linear
                .m
                .iter()
                .flatten()
                .map(|value| value * value)
                .sum::<f64>()
                .sqrt();
        let step = chord_step(world_radius, tolerance * 0.5);
        let divisions = (TAU / step).ceil() as usize;
        let mut columns = left.iter().chain(&right).map(|p| p.0).collect::<Vec<_>>();
        columns.extend((0..=divisions).map(|index| start + TAU * index as f64 / divisions as f64));
        columns.sort_by(f64::total_cmp);
        columns.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
        let value_at = |ring: &[(f64, f64, Vector3)], u: f64| {
            let index = ring.partition_point(|p| p.0 < u).clamp(1, ring.len() - 1);
            let (u0, v0, p0) = ring[index - 1];
            let (u1, v1, p1) = ring[index];
            let t = ((u - u0) / (u1 - u0)).clamp(0.0, 1.0);
            (v0 + (v1 - v0) * t, p0 + (p1 - p0) * t)
        };
        let width = columns
            .iter()
            .map(|&u| (value_at(&right, u).0 - value_at(&left, u).0).abs())
            .fold(0.0, f64::max);
        let rows = (width / step).ceil().max(1.0) as usize;
        for pair in columns.windows(2) {
            let at = |u: f64, row: usize| {
                let (v0, p0) = value_at(&left, u);
                let (v1, p1) = value_at(&right, u);
                let v = v0 + (v1 - v0) * row as f64 / rows as f64;
                let uv = if swap { (v, u) } else { (u, v) };
                // Extra grid columns must stay on the shared sampled edge
                // chords, rather than opening cracks against adjacent faces.
                let point = if row == 0 {
                    p0
                } else if row == rows {
                    p1
                } else {
                    point_at(uv.0, uv.1)
                };
                (uv.0, uv.1, point)
            };
            for row in 0..rows {
                let a = at(pair[0], row);
                let b = at(pair[1], row);
                let c = at(pair[1], row + 1);
                let d = at(pair[0], row + 1);
                emit([a, b, c]);
                emit([a, c, d]);
            }
        }
        return;
    }
    // Put holes in the same periodic copy as the exterior, even when
    // their first points lie on opposite sides of atan2's branch cut.
    let mean = |ring: &Vec<(f64, f64)>| {
        ring.iter()
            .fold((0.0, 0.0), |sum, p| (sum.0 + p.0, sum.1 + p.1))
    };
    let reference = parameters.iter().max_by_key(|ring| ring.len()).unwrap();
    let reference_mean = mean(reference);
    let reference_mean = (
        reference_mean.0 / reference.len() as f64,
        reference_mean.1 / reference.len() as f64,
    );
    for ring in &mut parameters {
        let center = mean(ring);
        let shift_u = ((reference_mean.0 - center.0 / ring.len() as f64) / TAU).round() * TAU;
        let shift_v = ((reference_mean.1 - center.1 / ring.len() as f64) / TAU).round() * TAU;
        for point in ring {
            point.0 += shift_u;
            point.1 += shift_v;
        }
    }
    let Some((parameters, indices, sources)) =
        triangulate_in_lengths(&parameters, &point_at, tolerance, &boundaries)
    else {
        return;
    };
    for triangle in indices {
        emit(triangle.map(|index| {
            let uv = parameters[index];
            (
                uv.0,
                uv.1,
                sources[index].unwrap_or_else(|| point_at(uv.0, uv.1)),
            )
        }));
    }
}

fn unwrap_angle(angle: f64, previous: f64) -> f64 {
    previous + (angle - previous + PI).rem_euclid(TAU) - PI
}

/// Rotate a closed winding ring to a common seam, retaining its sample points.
fn periodic_parameter_ring(
    ring: &[(f64, f64)],
    points: &[Vector3],
    start: f64,
) -> Vec<(f64, f64, Vector3)> {
    let mut ring = ring
        .iter()
        .zip(points)
        .map(|(&(u, v), &point)| (start + (u - start).rem_euclid(TAU), v, point))
        .collect::<Vec<_>>();
    ring.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first_u, first_v, first_point) = ring[0];
    let (last_u, last_v, last_point) = *ring.last().unwrap();
    let span = first_u + TAU - last_u;
    let t = if span > 1e-12 {
        (start + TAU - last_u) / span
    } else {
        0.0
    };
    let v = last_v + (first_v - last_v) * t;
    let point = last_point + (first_point - last_point) * t;
    let mut result = vec![(start, v, point)];
    result.extend(
        ring.into_iter()
            .filter(|&(u, _, _)| u > start + 1e-10 && u < start + TAU - 1e-10),
    );
    result.push((start + TAU, v, point));
    result
}

fn facet_trimmed_spline(
    patch: &SatBSplineSurface,
    parameters: &[Vec<(f64, f64)>],
    boundaries: &[Vec<Vector3>],
    sense: Sense,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    let u0 = knot_start(&patch.u_knots, patch.degree_u);
    let u1 = knot_end(&patch.u_knots, patch.degree_u);
    let v0 = knot_start(&patch.v_knots, patch.degree_v);
    let v1 = knot_end(&patch.v_knots, patch.degree_v);
    if u1 <= u0 || v1 <= v0 || parameters.len() != boundaries.len() {
        facet_spline(patch, sense, place, tolerance, tess);
        return;
    }
    // A malformed or periodic p-curve should never make the evaluator clamp
    // an entire trim to one side of the patch. Let the untrimmed fallback
    // handle such data at the caller when no usable p-curves are available.
    let in_domain = |(u, v): &(f64, f64)| {
        *u >= u0 - 1e-7 && *u <= u1 + 1e-7 && *v >= v0 - 1e-7 && *v <= v1 + 1e-7
    };
    if parameters
        .iter()
        .any(|ring| ring.len() < 3 || ring.iter().any(|uv| !in_domain(uv)))
    {
        facet_spline(patch, sense, place, tolerance, tess);
        return;
    }
    let tolerance = if place.explicit_tolerance {
        tolerance
    } else {
        let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in boundaries.iter().flatten() {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            min.z = min.z.min(p.z);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
            max.z = max.z.max(p.z);
        }
        let diag = (max - min).length();
        if diag.is_finite() && diag > 1e-9 {
            tolerance.min((diag * 0.002).max(1e-4))
        } else {
            tolerance
        }
    };
    let at = |u: f64, v: f64| place.point(eval_spline(patch, u, v));
    let normal_at = |u: f64, v: f64| spline_normal_at(patch, u, v, u0, u1, v0, v1, sense, place);
    for group in parameter_regions(parameters) {
        let rings = group
            .iter()
            .map(|&index| parameters[index].clone())
            .collect::<Vec<_>>();
        let source_rings = group
            .iter()
            .map(|&index| boundaries[index].clone())
            .collect::<Vec<_>>();
        let Some((parameters, indices, sources)) =
            triangulate_in_lengths(&rings, &at, tolerance, &source_rings)
        else {
            continue;
        };
        for triangle in indices {
            let points = triangle.map(|index| {
                let (u, v) = parameters[index];
                sources[index].unwrap_or_else(|| at(u, v))
            });
            let normals = triangle.map(|index| {
                let (u, v) = parameters[index];
                normal_at(u, v)
            });
            push_triangle(
                tess, points[0], points[1], points[2], normals[0], normals[1], normals[2],
            );
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "one argument per parameter of the geometry it computes: the surface, the parameter point, its domain and the face's sense and placement")]
fn spline_normal_at(
    patch: &SatBSplineSurface,
    u: f64,
    v: f64,
    u0: f64,
    u1: f64,
    v0: f64,
    v1: f64,
    sense: Sense,
    place: &Placement,
) -> Vector3 {
    // Use central differences in the interior and a one-sided difference at
    // the domain boundary. The old forward-only estimate collapsed to zero
    // on the final row/column, producing UNIT_Z fallback normals and visible
    // dark triangular fans on ruled spline faces.
    let du_step = ((u1 - u0) * 1e-4).max(1e-7);
    let dv_step = ((v1 - v0) * 1e-4).max(1e-7);
    let (u_left, u_right) = ((u - du_step).max(u0), (u + du_step).min(u1));
    let (v_left, v_right) = ((v - dv_step).max(v0), (v + dv_step).min(v1));
    let du = eval_spline(patch, u_right, v) - eval_spline(patch, u_left, v);
    let dv = eval_spline(patch, u, v_right) - eval_spline(patch, u, v_left);
    let mut normal = unit(place.normal(du.cross(&dv))).unwrap_or(Vector3::UNIT_Z);
    if sense == Sense::Reversed {
        normal = normal * -1.0;
    }
    normal
}

fn facet_spline(
    patch: &SatBSplineSurface,
    sense: Sense,
    place: &Placement,
    tolerance: f64,
    tess: &mut Tessellation,
) {
    let u0 = knot_start(&patch.u_knots, patch.degree_u);
    let u1 = knot_end(&patch.u_knots, patch.degree_u);
    let v0 = knot_start(&patch.v_knots, patch.degree_v);
    let v1 = knot_end(&patch.v_knots, patch.degree_v);
    if u1 <= u0 || v1 <= v0 {
        return;
    }
    let tolerance = if place.explicit_tolerance {
        tolerance
    } else {
        let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for cp in &patch.control_points {
            let p = place.point(cartesian(*cp));
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            min.z = min.z.min(p.z);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
            max.z = max.z.max(p.z);
        }
        let diag = (max - min).length();
        if diag.is_finite() && diag > 1e-9 {
            tolerance.min((diag * 0.002).max(1e-4))
        } else {
            tolerance
        }
    };
    let mut divisions = 4usize;
    while divisions < 64 && !spline_grid_flat(patch, u0, u1, v0, v1, divisions, tolerance) {
        divisions *= 2;
    }
    let at = |u: f64, v: f64| place.point(eval_spline(patch, u, v));
    let normal_at = |u: f64, v: f64| spline_normal_at(patch, u, v, u0, u1, v0, v1, sense, place);
    for row in 0..divisions {
        for column in 0..divisions {
            let u_a = u0 + (u1 - u0) * (column as f64 / divisions as f64);
            let u_b = u0 + (u1 - u0) * ((column + 1) as f64 / divisions as f64);
            let v_a = v0 + (v1 - v0) * (row as f64 / divisions as f64);
            let v_b = v0 + (v1 - v0) * ((row + 1) as f64 / divisions as f64);
            let a = at(u_a, v_a);
            let b = at(u_b, v_a);
            let c = at(u_b, v_b);
            let d = at(u_a, v_b);
            push_triangle(
                tess,
                a,
                b,
                c,
                normal_at(u_a, v_a),
                normal_at(u_b, v_a),
                normal_at(u_b, v_b),
            );
            push_triangle(
                tess,
                a,
                c,
                d,
                normal_at(u_a, v_a),
                normal_at(u_b, v_b),
                normal_at(u_a, v_b),
            );
        }
    }
    // Each parameter line of a tensor-product B-spline surface is itself a
    // NURBS curve. Extract those curves and hand the GPU the analytic pieces
    // instead of sampled chords, matching the analytic edge pipeline.
    for step in 0..=4 {
        let u = u0 + (u1 - u0) * (step as f64 / 4.0);
        if let Some((degree, points, weights, knots)) = spline_isocurve(patch, u, false, place) {
            tess.isoline_curves
                .extend(super::curves::nurbs_curves_range(
                    degree, &points, &weights, &knots, v0, v1,
                ));
        }
        let v = v0 + (v1 - v0) * (step as f64 / 4.0);
        if let Some((degree, points, weights, knots)) = spline_isocurve(patch, v, true, place) {
            tess.isoline_curves
                .extend(super::curves::nurbs_curves_range(
                    degree, &points, &weights, &knots, u0, u1,
                ));
        }
    }
}

/// A rational NURBS curve: degree, control points, weights and knots.
type NurbsCurve = (usize, Vec<Vector3>, Vec<f64>, Vec<f64>);

/// Extract one parameter line of a tensor-product B-spline surface as a
/// rational NURBS curve in world space. `along_u` selects a curve that varies
/// with U at fixed V; otherwise it varies with V at fixed U.
fn spline_isocurve(
    patch: &SatBSplineSurface,
    fixed: f64,
    along_u: bool,
    place: &Placement,
) -> Option<NurbsCurve> {
    let columns = patch.control_count_u.max(1);
    let rows = patch.control_count_v.max(1);
    let (degree, knots, count) = if along_u {
        (patch.degree_u, patch.u_knots.clone(), columns)
    } else {
        (patch.degree_v, patch.v_knots.clone(), rows)
    };
    if count < 2 || knots.len() < count + degree + 1 {
        return None;
    }
    let (cross_degree, cross_knots) = if along_u {
        (patch.degree_v, patch.v_knots.as_slice())
    } else {
        (patch.degree_u, patch.u_knots.as_slice())
    };
    let mut points = Vec::with_capacity(count);
    let mut weights = Vec::with_capacity(count);
    for index in 0..count {
        let controls: Vec<[f64; 4]> = if along_u {
            (0..rows)
                .map(|row| patch.control_points.get(row * columns + index).copied())
                .collect::<Option<_>>()?
        } else {
            (0..columns)
                .map(|column| patch.control_points.get(index * columns + column).copied())
                .collect::<Option<_>>()?
        };
        let point = de_boor_homogeneous(cross_degree, cross_knots, &controls, fixed);
        let weight = if point[3].abs() > 1e-12 {
            point[3]
        } else {
            1.0
        };
        points.push(place.point(Vector3::new(
            point[0] / weight,
            point[1] / weight,
            point[2] / weight,
        )));
        weights.push(weight);
    }
    Some((degree, points, weights, knots))
}

fn spline_grid_flat(
    patch: &SatBSplineSurface,
    u0: f64,
    u1: f64,
    v0: f64,
    v1: f64,
    divisions: usize,
    tolerance: f64,
) -> bool {
    for row in 0..divisions {
        for column in 0..divisions {
            let u_a = u0 + (u1 - u0) * (column as f64 / divisions as f64);
            let u_b = u0 + (u1 - u0) * ((column + 1) as f64 / divisions as f64);
            let v_a = v0 + (v1 - v0) * (row as f64 / divisions as f64);
            let v_b = v0 + (v1 - v0) * ((row + 1) as f64 / divisions as f64);
            let corners = [
                eval_spline(patch, u_a, v_a),
                eval_spline(patch, u_b, v_a),
                eval_spline(patch, u_b, v_b),
                eval_spline(patch, u_a, v_b),
            ];
            let middle = eval_spline(patch, (u_a + u_b) * 0.5, (v_a + v_b) * 0.5);
            let bilinear = (corners[0] + corners[1] + corners[2] + corners[3]) * 0.25;
            if (middle - bilinear).length() > tolerance {
                return false;
            }
        }
    }
    true
}

/// The edge's parameter range on its straight or elliptic curve. ACIS 4.00
/// edges store none, so it is recovered from the vertices: projected onto a
/// line, or as angles on an ellipse, the edge running forward along the
/// curve unless its sense is reversed and a closed edge making a full turn.
/// `None` for other curves or missing vertices.
fn edge_parameters(
    document: &SatDocument,
    edge: &crate::entities::acis::SatEdge<'_>,
) -> Option<(f64, f64)> {
    let start = vertex_point(document, edge.start_vertex());
    let end = vertex_point(document, edge.end_vertex());
    if let Some((t0, t1)) = edge.parameters() {
        // The SAB reader pads ACIS 4.00 edges with exactly 0 in both slots.
        // Between two distinct vertices that is no range at all. Any other
        // empty range is left as stored (and such an edge falls back to its
        // chord).
        let distinct =
            matches!((start, end), (Some(a), Some(b)) if (a - b).length_squared() > 1e-12);
        if !(t0 == 0.0 && t1 == 0.0 && distinct) {
            let curve = document.resolve(edge.curve());
            let at = |parameter: f64| -> Option<Vector3> {
                let curve = curve?;
                if let Some(straight) = SatStraightCurve::from_record(curve) {
                    return Some(
                        vec3(straight.root_point()) + vec3(straight.direction()) * parameter,
                    );
                }
                SatEllipseCurve::from_record(curve)
                    .map(|ellipse| ellipse_point(&ellipse, parameter))
            };
            return Some(curve_range(document, edge, (t0, t1), at));
        }
    }
    let curve = document.resolve(edge.curve())?;
    let (start, end) = (start?, end?);
    if let Some(straight) = SatStraightCurve::from_record(curve) {
        let root = vec3(straight.root_point());
        let direction = vec3(straight.direction());
        let length_squared = direction.length_squared();
        if length_squared <= 1e-24 {
            return None;
        }
        let along = |point: Vector3| (point - root).dot(&direction) / length_squared;
        return Some((along(start), along(end)));
    }
    if let Some(ellipse) = SatEllipseCurve::from_record(curve) {
        let center = vec3(ellipse.center());
        let major = vec3(ellipse.major_axis());
        let normal = unit(vec3(ellipse.normal())).unwrap_or(Vector3::UNIT_Z);
        let minor = normal.cross(&major) * ellipse.ratio();
        if major.length_squared() <= 1e-24 || minor.length_squared() <= 1e-24 {
            return None;
        }
        let angle = |point: Vector3| {
            let offset = point - center;
            (offset.dot(&minor) / minor.length_squared())
                .atan2(offset.dot(&major) / major.length_squared())
        };
        let (from, to) = (angle(start), angle(end));
        let reversed = edge.sense() == Sense::Reversed;
        let mut sweep = if reversed {
            -(from - to).rem_euclid(TAU)
        } else {
            (to - from).rem_euclid(TAU)
        };
        if sweep.abs() < 1e-9 || (start - end).length_squared() <= 1e-12 {
            sweep = if reversed { -TAU } else { TAU };
        }
        return Some((from, from + sweep));
    }
    None
}

/// The curve parameters of a stored edge range, in edge order.
///
/// ACIS stores the range in the edge's own direction. When the edge runs
/// against its curve (`reversed`), edge parameter `s` is curve parameter
/// `-s`, so the stored `[s0, s1]` is the curve span `-s0 → -s1`. Some writers
/// store the curve span itself instead; the reading whose ends land on the
/// edge's vertices wins, and without vertices the ACIS rule is taken.
fn curve_range(
    document: &SatDocument,
    edge: &crate::entities::acis::SatEdge<'_>,
    (t0, t1): (f64, f64),
    at: impl Fn(f64) -> Option<Vector3>,
) -> (f64, f64) {
    if edge.sense() != Sense::Reversed {
        return (t0, t1);
    }
    let negated = (-t0, -t1);
    let start = vertex_point(document, edge.start_vertex());
    let end = vertex_point(document, edge.end_vertex());
    let miss = |(from, to): (f64, f64)| -> Option<f64> {
        let mut total = 0.0;
        let mut any = false;
        for (vertex, parameter) in [(start, from), (end, to)] {
            if let Some(vertex) = vertex {
                total += (at(parameter)? - vertex).length();
                any = true;
            }
        }
        any.then_some(total)
    };
    match (miss((t0, t1)), miss(negated)) {
        (Some(stored), Some(flipped)) if stored < flipped => (t0, t1),
        _ => negated,
    }
}

fn analytic_edge(
    document: &SatDocument,
    edge: &crate::entities::acis::SatEdge<'_>,
) -> Option<Vec<super::scene::Curve>> {
    let curve = document.resolve(edge.curve())?;
    let (t0, t1) =
        edge_parameters(document, edge).unwrap_or((edge.start_param(), edge.end_param()));
    if !t0.is_finite() || !t1.is_finite() {
        return None;
    }
    if let Some(straight) = SatStraightCurve::from_record(curve) {
        let root = vec3(straight.root_point());
        let direction = vec3(straight.direction());
        return Some(vec![super::scene::Curve::Line {
            start: root + direction * t0,
            end: root + direction * t1,
        }]);
    }
    if let Some(ellipse) = SatEllipseCurve::from_record(curve) {
        let center = vec3(ellipse.center());
        let major = vec3(ellipse.major_axis());
        if major.length_squared() <= 1e-18 {
            return None;
        }
        let normal = unit(vec3(ellipse.normal())).unwrap_or(Vector3::UNIT_Z);
        let minor = normal.cross(&major) * ellipse.ratio();
        let sweep = ellipse_edge_sweep(document, edge)?;
        return Some(vec![super::scene::Curve::Elliptic {
            center,
            u: major,
            v: minor,
            start: t0,
            sweep,
        }]);
    }
    if let Some(spline) = SatIntCurve::from_record(curve) {
        let (degree, knots, control) = spline.bspline_in(document)?;
        let mut points = Vec::with_capacity(control.len());
        let mut weights = Vec::with_capacity(control.len());
        for &[x, y, z, weight] in &control {
            let weight = if weight.is_finite() && weight > 1e-12 {
                weight
            } else {
                1.0
            };
            points.push(Vector3::new(x / weight, y / weight, z / weight));
            weights.push(weight);
        }
        let (start, end) = spline_edge_parameters(document, edge, degree, &knots, &control)?;
        let curves = domain_spans(&knots, degree, start, end)
            .into_iter()
            .flat_map(|(from, to)| {
                super::curves::nurbs_curves_range(degree, &points, &weights, &knots, from, to)
            })
            .collect::<Vec<_>>();
        if !curves.is_empty() {
            return Some(curves);
        }
    }
    None
}

fn ellipse_edge_sweep(
    document: &SatDocument,
    edge: &crate::entities::acis::SatEdge<'_>,
) -> Option<f64> {
    let (first, last) =
        edge_parameters(document, edge).unwrap_or((edge.start_param(), edge.end_param()));
    let sweep = last - first;
    if !sweep.is_finite() {
        return None;
    }
    if sweep.abs() >= 1e-8 {
        return Some(sweep);
    }
    let start = vertex_point(document, edge.start_vertex());
    let end = vertex_point(document, edge.end_vertex());
    if let (Some(start), Some(end)) = (start, end) {
        if (start - end).length_squared() > 1e-12 {
            return None;
        }
    }
    Some(TAU.copysign(if sweep < 0.0 { -1.0 } else { 1.0 }))
}

fn sample_edge(
    document: &SatDocument,
    edge: &crate::entities::acis::SatEdge<'_>,
    tolerance: f64,
) -> Vec<Vector3> {
    let start = vertex_point(document, edge.start_vertex());
    let end = vertex_point(document, edge.end_vertex());
    let Some(curve) = document.resolve(edge.curve()) else {
        return match (start, end) {
            (Some(point), _) => vec![point],
            (None, Some(point)) => vec![point],
            (None, None) => Vec::new(),
        };
    };
    let (t0, t1) =
        edge_parameters(document, edge).unwrap_or((edge.start_param(), edge.end_param()));
    if let Some(straight) = SatStraightCurve::from_record(curve) {
        let root = vec3(straight.root_point());
        let direction = vec3(straight.direction());
        return sample_parameter(t0, t1, tolerance, |parameter| root + direction * parameter);
    }
    // An ellipse or spline edge whose parameter range cannot be recovered
    // falls through to the chord between its vertices below, so every face
    // that uses it still gets a closed boundary.
    if let Some(ellipse) = SatEllipseCurve::from_record(curve) {
        if let Some(sweep) = ellipse_edge_sweep(document, edge) {
            if sweep.abs() >= TAU - 1e-8 {
                return sample_parameter_with_turn(t0, t0 + sweep, tolerance, 0.08, |parameter| {
                    ellipse_point(&ellipse, parameter)
                });
            }
            return sample_parameter(t0, t0 + sweep, tolerance, |parameter| {
                ellipse_point(&ellipse, parameter)
            });
        }
    }
    if let Some(spline) = SatIntCurve::from_record(curve) {
        if let Some((degree, knots, control)) = spline.bspline_in(document) {
            // The displayed edge is analytic. These points are only the
            // shared boundary vertices consumed by face triangulation, so
            // keep them sufficiently dense for neighboring curved faces to
            // remain watertight.
            if let Some((t0, t1)) = spline_edge_parameters(document, edge, degree, &knots, &control)
            {
                return sample_parameter_with_turn(
                    t0,
                    t1,
                    tolerance.min(0.05),
                    0.08,
                    |parameter| {
                        de_boor(
                            degree,
                            &knots,
                            &control,
                            wrap_parameter(&knots, degree, parameter),
                        )
                    },
                );
            }
        }
        // An intcurve saved without its fitted spline: follow one of the
        // edge's p-curves on its face's surface instead of the chord.
        if let (Some(start), Some(end)) = (start, end) {
            if let Some(points) = pcurve_edge_samples(document, edge, start, end, tolerance) {
                return points;
            }
        }
    }
    match (start, end) {
        (Some(start), Some(end)) if (end - start).length_squared() > 1e-16 => vec![start, end],
        (Some(point), _) | (_, Some(point)) => vec![point],
        (None, None) => Vec::new(),
    }
}

/// Samples of an edge along a p-curve of one of its coedges, evaluated on
/// that coedge's face surface when it is a readable B-spline, from `start`
/// to `end` (the edge's vertices, kept exactly). `None` when no coedge
/// offers such a p-curve or its ends miss the vertices.
fn pcurve_edge_samples(
    document: &SatDocument,
    edge: &crate::entities::acis::SatEdge<'_>,
    start: Vector3,
    end: Vector3,
    tolerance: f64,
) -> Option<Vec<Vector3>> {
    let first = edge.coedge();
    let mut cursor = first;
    for _ in 0..8 {
        let coedge = SatCoedge::from_record(document.resolve(cursor)?)?;
        let samples = (|| {
            let pcurve = SatPCurve::from_record(document.resolve(coedge.pcurve())?)?;
            let loop_ = SatLoop::from_record(document.resolve(coedge.owner_loop())?)?;
            let face = SatFace::from_record(document.resolve(loop_.face())?)?;
            let surface = SatSplineSurface::from_record(document.resolve(face.surface())?)?;
            let patch = surface.bspline(document)?;
            let rough = pcurve.sample_in(document, 8);
            let length: f64 = rough
                .windows(2)
                .map(|pair| {
                    (eval_spline(&patch, pair[1].0, pair[1].1)
                        - eval_spline(&patch, pair[0].0, pair[0].1))
                    .length()
                })
                .sum();
            let segments = ((length / tolerance.max(1e-6)).sqrt().ceil() as usize).clamp(8, 256);
            let mut points = pcurve
                .sample_in(document, segments)
                .into_iter()
                .map(|(u, v)| eval_spline(&patch, u, v))
                .collect::<Vec<_>>();
            if points.len() < 2 {
                return None;
            }
            let miss = |a: Vector3, b: Vector3| (a - start).length() + (b - end).length();
            let (first, last) = (points[0], *points.last()?);
            if miss(last, first) < miss(first, last) {
                points.reverse();
            }
            let limit = ((start - end).length() * 0.05).max(tolerance * 4.0).max(1e-6);
            if miss(points[0], *points.last()?) > limit {
                return None;
            }
            points[0] = start;
            *points.last_mut()? = end;
            Some(points)
        })();
        if samples.is_some() {
            return samples;
        }
        cursor = coedge.partner();
        if cursor.is_null() || cursor == first {
            break;
        }
    }
    None
}

/// Parameter range of a spline edge.
///
/// The stored range is used when it is not empty. Some SAB solids store an
/// empty range (`t = [0, 0]`) for an open edge between distinct vertices;
/// the range is then recovered by projecting both vertices onto the curve.
/// `None` means the edge cannot be placed on its curve, and the caller falls
/// back to the chord between the vertices.
fn spline_edge_parameters(
    document: &SatDocument,
    edge: &crate::entities::acis::SatEdge<'_>,
    degree: usize,
    knots: &[f64],
    control: &[[f64; 4]],
) -> Option<(f64, f64)> {
    let t0 = edge.start_param();
    let t1 = edge.end_param();
    if !t0.is_finite() || !t1.is_finite() {
        return None;
    }
    if (t1 - t0).abs() > 1e-12 {
        return Some(curve_range(document, edge, (t0, t1), |parameter| {
            Some(de_boor(degree, knots, control, parameter))
        }));
    }
    let start = vertex_point(document, edge.start_vertex())?;
    let end = vertex_point(document, edge.end_vertex())?;
    let chord = (start - end).length();
    if chord * chord > 1e-12 {
        // Vertices must lie on the curve to within a small fraction of the
        // edge, or the projection is not this edge.
        let limit = (chord * 1e-3).max(1e-6);
        let (from, from_distance) = spline_parameter_of(degree, knots, control, start)?;
        let (to, to_distance) = spline_parameter_of(degree, knots, control, end)?;
        if !(from_distance <= limit && to_distance <= limit && (to - from).abs() > 1e-12) {
            return None;
        }
        // On a closed curve the edge runs in its own direction from `from` to
        // `to`, across the seam when needed: forward edges increase the curve
        // parameter, reversed ones decrease it. Without this the complement
        // of the edge would be taken whenever the vertices straddle the seam.
        let low = *knots.get(degree)?;
        let high = *knots.get(knots.len().checked_sub(degree + 1)?)?;
        let period = high - low;
        let closed = period > 1e-12
            && (de_boor(degree, knots, control, low) - de_boor(degree, knots, control, high))
                .length()
                <= limit;
        let to = match edge.sense() {
            Sense::Forward if closed && to < from => to + period,
            Sense::Reversed if closed && to > from => to - period,
            _ => to,
        };
        return Some((from, to));
    }
    let domain_start = *knots.get(degree)?;
    let domain_end = *knots.get(knots.len().checked_sub(degree + 1)?)?;
    (domain_end - domain_start > 1e-12).then_some((domain_start, domain_end))
}

/// `parameter` brought into a closed spline's domain. A seam-crossing edge
/// range from [`spline_edge_parameters`] may run past either end.
fn wrap_parameter(knots: &[f64], degree: usize, parameter: f64) -> f64 {
    let (Some(&low), Some(&high)) = (
        knots.get(degree),
        knots
            .len()
            .checked_sub(degree + 1)
            .and_then(|index| knots.get(index)),
    ) else {
        return parameter;
    };
    let period = high - low;
    if period <= 1e-12 || (low - 1e-12..=high + 1e-12).contains(&parameter) {
        return parameter;
    }
    low + (parameter - low).rem_euclid(period)
}

/// A seam-crossing range split into in-domain pieces, in edge order.
fn domain_spans(knots: &[f64], degree: usize, start: f64, end: f64) -> Vec<(f64, f64)> {
    let (Some(&low), Some(&high)) = (
        knots.get(degree),
        knots
            .len()
            .checked_sub(degree + 1)
            .and_then(|index| knots.get(index)),
    ) else {
        return vec![(start, end)];
    };
    let period = high - low;
    if end > high + 1e-12 && period > 1e-12 {
        vec![(start, high), (low, end - period)]
    } else if end < low - 1e-12 && period > 1e-12 {
        vec![(start, low), (high, end + period)]
    } else {
        vec![(start, end)]
    }
}

/// Curve parameter nearest `point` on a clamped B-spline, and the distance.
/// A dense scan of the domain picks the closest sample, and a golden-section
/// search refines it between the neighbouring samples.
fn spline_parameter_of(
    degree: usize,
    knots: &[f64],
    control: &[[f64; 4]],
    point: Vector3,
) -> Option<(f64, f64)> {
    let low = *knots.get(degree)?;
    let high = *knots.get(knots.len().checked_sub(degree + 1)?)?;
    if (high - low).partial_cmp(&1e-12) != Some(std::cmp::Ordering::Greater) || control.is_empty() {
        return None;
    }
    let distance = |parameter: f64| (de_boor(degree, knots, control, parameter) - point).length();
    const SAMPLES: usize = 512;
    let step = (high - low) / SAMPLES as f64;
    let (best, _) = (0..=SAMPLES)
        .map(|index| {
            let parameter = low + step * index as f64;
            (parameter, distance(parameter))
        })
        .fold((low, f64::INFINITY), |best, sample| {
            if sample.1 < best.1 {
                sample
            } else {
                best
            }
        });
    let mut a = (best - step).max(low);
    let mut b = (best + step).min(high);
    let ratio = (5f64.sqrt() - 1.0) * 0.5;
    let mut c = b - (b - a) * ratio;
    let mut d = a + (b - a) * ratio;
    let (mut fc, mut fd) = (distance(c), distance(d));
    for _ in 0..80 {
        if fc < fd {
            b = d;
            d = c;
            fd = fc;
            c = b - (b - a) * ratio;
            fc = distance(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + (b - a) * ratio;
            fd = distance(d);
        }
    }
    let refined = (a + b) * 0.5;
    let refined_distance = distance(refined);
    // The scan sample may already be exact (for example a domain end).
    let best_distance = distance(best);
    Some(if best_distance <= refined_distance {
        (best, best_distance)
    } else {
        (refined, refined_distance)
    })
}

fn vertex_point(
    document: &SatDocument,
    pointer: crate::entities::acis::SatPointer,
) -> Option<Vector3> {
    let vertex = crate::entities::acis::SatVertex::from_record(document.resolve(pointer)?)?;
    let point = crate::entities::acis::SatPoint::from_record(document.resolve(vertex.point())?)?;
    Some(vec3(point.position()))
}

fn ellipse_point(ellipse: &SatEllipseCurve<'_>, parameter: f64) -> Vector3 {
    let center = vec3(ellipse.center());
    let major = vec3(ellipse.major_axis());
    let normal = unit(vec3(ellipse.normal())).unwrap_or(Vector3::UNIT_Z);
    let minor = normal.cross(&major) * ellipse.ratio();
    center + major * parameter.cos() + minor * parameter.sin()
}

fn sample_parameter(
    start: f64,
    end: f64,
    tolerance: f64,
    eval: impl Fn(f64) -> Vector3,
) -> Vec<Vector3> {
    sample_parameter_with_turn(start, end, tolerance, 0.25, eval)
}

fn sample_parameter_with_turn(
    start: f64,
    end: f64,
    tolerance: f64,
    max_turn: f64,
    eval: impl Fn(f64) -> Vector3,
) -> Vec<Vector3> {
    if !start.is_finite() || !end.is_finite() || (end - start).abs() <= 1e-15 {
        return vec![eval(start)];
    }
    let mut points = vec![eval(start)];
    subdivide(start, end, tolerance, max_turn, &eval, &mut points, 0);
    let last = eval(end);
    if points
        .last()
        .is_none_or(|point| (*point - last).length_squared() > 1e-16)
    {
        points.push(last);
    }
    points
}

fn subdivide(
    start: f64,
    end: f64,
    tolerance: f64,
    max_turn: f64,
    eval: &impl Fn(f64) -> Vector3,
    points: &mut Vec<Vector3>,
    depth: u32,
) {
    if depth >= 16 {
        return;
    }
    let middle_parameter = (start + end) * 0.5;
    let middle = eval(middle_parameter);
    let left = *points.last().unwrap();
    let right = eval(end);
    let chord = right - left;
    let length = chord.length();
    let sagitta = if length <= 1e-12 {
        (middle - left).length()
    } else {
        let t = ((middle - left).dot(&chord) / (length * length)).clamp(0.0, 1.0);
        (middle - (left + chord * t)).length()
    };
    let turn = {
        let a = middle - left;
        let b = right - middle;
        let denom = a.length() * b.length();
        if denom <= 1e-12 {
            0.0
        } else {
            (a.dot(&b) / denom).clamp(-1.0, 1.0).acos()
        }
    };
    if sagitta > tolerance || turn > max_turn {
        subdivide(
            start,
            middle_parameter,
            tolerance,
            max_turn,
            eval,
            points,
            depth + 1,
        );
        points.push(middle);
        subdivide(
            middle_parameter,
            end,
            tolerance,
            max_turn,
            eval,
            points,
            depth + 1,
        );
    }
}

fn eval_spline(patch: &SatBSplineSurface, u: f64, v: f64) -> Vector3 {
    let columns = patch.control_count_u.max(1);
    let rows = patch.control_count_v.max(1);
    let mut curve = Vec::with_capacity(rows);
    for row in 0..rows {
        let controls: Vec<[f64; 4]> = (0..columns)
            .map(|column| {
                patch
                    .control_points
                    .get(row * columns + column)
                    .copied()
                    .unwrap_or([0.0, 0.0, 0.0, 1.0])
            })
            .collect();
        curve.push(de_boor_homogeneous(
            patch.degree_u,
            &patch.u_knots,
            &controls,
            u,
        ));
    }
    cartesian(de_boor_homogeneous(
        patch.degree_v,
        &patch.v_knots,
        &curve,
        v,
    ))
}

fn de_boor(degree: usize, knots: &[f64], control: &[[f64; 4]], parameter: f64) -> Vector3 {
    cartesian(de_boor_homogeneous(degree, knots, control, parameter))
}

fn de_boor_homogeneous(
    degree: usize,
    knots: &[f64],
    control: &[[f64; 4]],
    parameter: f64,
) -> [f64; 4] {
    if control.is_empty() || knots.len() < 2 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let degree = degree.min(control.len().saturating_sub(1));
    let domain_start = knots.get(degree).copied().unwrap_or(0.0);
    let domain_end = knots
        .get(knots.len().saturating_sub(degree + 1))
        .copied()
        .unwrap_or(domain_start);
    let parameter = parameter.clamp(domain_start.min(domain_end), domain_start.max(domain_end));
    let mut span = degree;
    while span + 1 < knots.len() && knots[span + 1] <= parameter && span + 1 < control.len() {
        span += 1;
    }
    span = span.min(control.len() - 1).max(degree);
    let mut work: Vec<[f64; 4]> = (0..=degree)
        .map(|offset| control[(span - degree + offset).min(control.len() - 1)])
        .collect();
    for round in 1..=degree {
        for index in (round..=degree).rev() {
            let knot_index = span - degree + index;
            let upper = knots
                .get(knot_index + degree - round + 1)
                .copied()
                .unwrap_or(0.0);
            let lower = knots.get(knot_index).copied().unwrap_or(0.0);
            let span_width = upper - lower;
            let weight = if span_width.abs() > 1e-12 {
                (parameter - lower) / span_width
            } else {
                0.0
            };
            for channel in 0..4 {
                work[index][channel] =
                    (1.0 - weight) * work[index - 1][channel] + weight * work[index][channel];
            }
        }
    }
    work[degree]
}

fn cartesian(point: [f64; 4]) -> Vector3 {
    let weight = if point[3].abs() > 1e-12 {
        point[3]
    } else {
        1.0
    };
    Vector3::new(point[0] / weight, point[1] / weight, point[2] / weight)
}

fn knot_start(knots: &[f64], degree: usize) -> f64 {
    knots.get(degree).copied().unwrap_or(0.0)
}

fn knot_end(knots: &[f64], degree: usize) -> f64 {
    knots
        .get(knots.len().saturating_sub(degree + 1))
        .copied()
        .unwrap_or(0.0)
}

/// Triangulate indexed faces. Each face keeps a constant normal, so creases
/// stay sharp. `None` indices are skipped.
pub(crate) fn facet_faces(vertices: &[Vector3], faces: &[Vec<usize>]) -> Tessellation {
    let mut tess = Tessellation::new();
    for face in faces {
        let polygon = face
            .iter()
            .filter_map(|index| vertices.get(*index).copied())
            .collect::<Vec<_>>();
        if polygon.len() < 3 {
            continue;
        }
        let normal = unit(newell(&polygon)).unwrap_or(Vector3::UNIT_Z);
        let (triangles, normals) = triangulate_plane(&[polygon], normal);
        let edge = face
            .iter()
            .filter_map(|index| vertices.get(*index).copied())
            .collect::<Vec<_>>();
        if edge.len() >= 2 {
            let mut closed = edge;
            closed.push(closed[0]);
            tess.edges.push(closed);
        }
        tess.triangles.extend(triangles);
        tess.normals.extend(normals);
    }
    tess
}

/// `m` rows by `n` columns, row-major. Closed flags wrap that direction.
pub(crate) fn facet_grid(
    vertices: &[Vector3],
    rows: usize,
    columns: usize,
    close_rows: bool,
    close_columns: bool,
) -> Tessellation {
    if rows < 2 || columns < 2 || vertices.len() < rows * columns {
        return Tessellation::new();
    }
    let mut faces = Vec::new();
    let row_count = if close_rows { rows } else { rows - 1 };
    let column_count = if close_columns { columns } else { columns - 1 };
    for row in 0..row_count {
        for column in 0..column_count {
            let next_row = (row + 1) % rows;
            let next_column = (column + 1) % columns;
            faces.push(vec![
                row * columns + column,
                row * columns + next_column,
                next_row * columns + next_column,
                next_row * columns + column,
            ]);
        }
    }
    facet_faces(vertices, &faces)
}

fn push_triangle(
    tess: &mut Tessellation,
    a: Vector3,
    b: Vector3,
    c: Vector3,
    na: Vector3,
    nb: Vector3,
    nc: Vector3,
) {
    if triangle_area(&a, &b, &c) <= 1e-14 {
        return;
    }
    tess.triangles.extend([a, b, c]);
    tess.normals.extend([na, nb, nc]);
}

fn model_tolerance(document: &SatDocument, place: &Placement) -> f64 {
    let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut grow = |point: Vector3| {
        min.x = min.x.min(point.x);
        min.y = min.y.min(point.y);
        min.z = min.z.min(point.z);
        max.x = max.x.max(point.x);
        max.y = max.y.max(point.y);
        max.z = max.z.max(point.z);
    };
    for record in &document.records {
        if let Some(point) = crate::entities::acis::SatPoint::from_record(record) {
            grow(place.point(vec3(point.position())));
        }
        if let Some(sphere) = SatSphereSurface::from_record(record) {
            let center = place.point(vec3(sphere.center()));
            let radius = sphere.radius().abs();
            let extent = place
                .linear
                .m
                .map(|row| radius * row.iter().map(|value| value * value).sum::<f64>().sqrt());
            let extent = Vector3::new(extent[0], extent[1], extent[2]);
            grow(center + extent);
            grow(center - extent);
        }
        if let Some(torus) = SatTorusSurface::from_record(record) {
            let center = place.point(vec3(torus.center()));
            let reach = torus.major_radius().abs() + torus.minor_radius().abs();
            grow(center + Vector3::new(reach, reach, reach));
            grow(center - Vector3::new(reach, reach, reach));
        }
        if let Some(spline) = SatSplineSurface::from_record(record) {
            if let Some(patch) = spline.bspline(document) {
                for control in &patch.control_points {
                    grow(place.point(cartesian(*control)));
                }
            }
        }
    }
    let diagonal = (max - min).length();
    if !diagonal.is_finite() || diagonal < 1e-9 {
        1e-4
    } else {
        (diagonal * 0.002).max(1e-6)
    }
}

fn chord_step(radius: f64, tolerance: f64) -> f64 {
    let radius = radius.abs().max(tolerance.max(1e-9));
    let ratio = (1.0 - tolerance / radius).clamp(-1.0, 1.0);
    let angle = 2.0 * ratio.acos();
    if angle.is_finite() {
        angle.clamp(0.08, PI / 2.0)
    } else {
        0.3
    }
}

fn newell(points: &[Vector3]) -> Vector3 {
    let mut normal = Vector3::ZERO;
    for index in 0..points.len() {
        let current = points[index];
        let next = points[(index + 1) % points.len()];
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    normal
}

fn plane_axis(normal: Vector3) -> Vector3 {
    let hint = if normal.x.abs() < 0.9 {
        Vector3::UNIT_X
    } else {
        Vector3::UNIT_Y
    };
    unit(normal.cross(&hint)).unwrap_or(Vector3::UNIT_X)
}

fn triangle_area(a: &Vector3, b: &Vector3, c: &Vector3) -> f64 {
    (*b - *a).cross(&(*c - *a)).length() * 0.5
}

fn oriented(normal: Vector3, sense: Sense) -> Vector3 {
    if sense == Sense::Reversed {
        normal * -1.0
    } else {
        normal
    }
}

fn vec3(value: (f64, f64, f64)) -> Vector3 {
    Vector3::new(value.0, value.1, value.2)
}

fn unit(value: Vector3) -> Option<Vector3> {
    let length = value.length();
    (length > 1e-12).then_some(value * (1.0 / length))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every edge rewritten in its equivalent reversed form: vertices
    /// swapped, sense reversed, parameter range negated (ACIS stores a
    /// reversed edge's range as the negated curve range, `[-t1, -t0]`).
    fn with_reversed_edges(mut document: SatDocument) -> SatDocument {
        use crate::entities::acis::SatToken;
        for record in &mut document.records {
            if !record.is_a("edge") || record.tokens.len() < 8 {
                continue;
            }
            let (Some(SatToken::Float(t0)), Some(SatToken::Float(t1))) =
                (record.tokens.get(2).cloned(), record.tokens.get(4).cloned())
            else {
                continue;
            };
            record.tokens.swap(1, 3);
            record.tokens[2] = SatToken::Float(-t1);
            record.tokens[4] = SatToken::Float(-t0);
            record.tokens[7] = SatToken::Ident("reversed".to_string());
        }
        document
    }

    fn edge_samples(document: &SatDocument) -> Vec<Vec<Vector3>> {
        document
            .records
            .iter()
            .filter_map(crate::entities::acis::SatEdge::from_record)
            .map(|edge| sample_edge(document, &edge, 0.01))
            .collect()
    }

    /// A closed degree-1 spline around the square A B C D A (parameters 0..4)
    /// and one edge on it from `from` to `to`, with no stored range (the
    /// ACIS 4.00 SAB padding), so the range comes from the vertices.
    fn closed_square_edge(from: [f64; 3], to: [f64; 3], sense: Sense) -> SatDocument {
        use crate::entities::acis::SatPointer;
        let ptr = SatPointer::new;
        let mut sat = SatDocument::new_body();
        let curve = sat.add_spline_curve(
            false,
            1,
            true,
            &[(0.0, 2), (1.0, 1), (2.0, 1), (3.0, 1), (4.0, 2)],
            &[
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [10.0, 10.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, 0.0],
            ],
            None,
            1.0e-9,
        );
        let p0 = sat.add_point(from[0], from[1], from[2]);
        let p1 = sat.add_point(to[0], to[1], to[2]);
        let v0 = sat.add_vertex(SatPointer::NULL, ptr(p0));
        let v1 = sat.add_vertex(SatPointer::NULL, ptr(p1));
        sat.add_edge(
            ptr(v0),
            0.0,
            ptr(v1),
            0.0,
            SatPointer::NULL,
            ptr(curve),
            sense,
        );
        sat
    }

    #[test]
    fn closed_spline_edges_wrap_across_the_seam_in_their_own_direction() {
        let passes = |points: &[Vector3], corner: Vector3| {
            points.iter().any(|point| (*point - corner).length() < 0.01)
        };
        let corner_d = Vector3::new(0.0, 10.0, 0.0);
        let corner_a = Vector3::new(0.0, 0.0, 0.0);
        // Forward from C (t = 2) to B (t = 1) runs C D A B, across the seam.
        let forward = closed_square_edge([10.0, 10.0, 0.0], [10.0, 0.0, 0.0], Sense::Forward);
        let samples = edge_samples(&forward).remove(0);
        assert!(
            passes(&samples, corner_d) && passes(&samples, corner_a),
            "{samples:?}"
        );
        assert!((samples[0] - Vector3::new(10.0, 10.0, 0.0)).length() < 1e-6);
        assert!((*samples.last().unwrap() - Vector3::new(10.0, 0.0, 0.0)).length() < 1e-6);
        // Reversed from B (t = 1) to C (t = 2) runs backwards: B A D C.
        let reversed = closed_square_edge([10.0, 0.0, 0.0], [10.0, 10.0, 0.0], Sense::Reversed);
        let samples = edge_samples(&reversed).remove(0);
        assert!(
            passes(&samples, corner_d) && passes(&samples, corner_a),
            "{samples:?}"
        );
        assert!((samples[0] - Vector3::new(10.0, 0.0, 0.0)).length() < 1e-6);
        // The analytic edge spans the same three sides.
        let edge = forward
            .records
            .iter()
            .find_map(crate::entities::acis::SatEdge::from_record)
            .unwrap();
        let curves = analytic_edge(&forward, &edge).unwrap();
        let length: f64 = curves
            .iter()
            .map(|curve| {
                let points = super::super::curves::sample_curve(curve, 64);
                points
                    .windows(2)
                    .map(|pair| (pair[1] - pair[0]).length())
                    .sum::<f64>()
            })
            .sum();
        assert!((length - 30.0).abs() < 1e-3, "analytic length {length}");
    }

    /// A box whose top face sits on a blend surface this faceter cannot
    /// evaluate (no fitted net), like rolling-ball fillets.
    fn box_with_unreadable_top() -> SatDocument {
        use crate::entities::acis::SatToken;
        let mut document =
            crate::entities::acis::primitives::build_box([0.0, 0.0, 0.0], 40.0, 20.0, 10.0);
        let top = document
            .records
            .iter()
            .filter_map(SatFace::from_record)
            .find_map(|face| {
                let surface = document.resolve(face.surface())?;
                let plane = SatPlaneSurface::from_record(surface)?;
                (plane.normal().2 > 0.5).then_some(surface.index)
            })
            .unwrap();
        let record = document
            .records
            .iter_mut()
            .find(|r| r.index == top)
            .unwrap();
        record.entity_type = "spline-surface".to_string();
        record.tokens = ["forward", "{", "rbblnsur", "nullbs", "}"]
            .into_iter()
            .map(|token| SatToken::Ident(token.to_string()))
            .collect();
        document
    }

    fn signed_volume(tess: &Tessellation) -> f64 {
        tess.triangles
            .as_chunks::<3>().0.iter()
            .map(|t| t[0].dot(&t[1].cross(&t[2])) / 6.0)
            .sum()
    }

    #[test]
    fn closed_shells_stored_inside_out_are_turned_outward() {
        let box_ = crate::entities::acis::primitives::build_box([3.0, 4.0, 5.0], 40.0, 20.0, 10.0);
        let mut tess = tessellate_with_tolerance(&box_, Some(0.05));
        let outward = signed_volume(&tess);
        assert!((outward - 8000.0).abs() < 1e-6, "{outward}");
        // The same shell, stored inside out: every face wound and lit inward.
        for (corners, normals) in tess
            .triangles
            .as_chunks_mut::<3>().0.iter_mut()
            .zip(tess.normals.as_chunks_mut::<3>().0.iter_mut())
        {
            corners.swap(1, 2);
            normals.swap(1, 2);
            for normal in normals {
                *normal = *normal * -1.0;
            }
        }
        assert!(signed_volume(&tess) < 0.0);
        orient_closed_shell(&mut tess);
        assert!((signed_volume(&tess) - 8000.0).abs() < 1e-6);
        for (corners, normals) in tess
            .triangles
            .as_chunks::<3>().0.iter()
            .zip(tess.normals.as_chunks::<3>().0.iter())
        {
            let geometric = (corners[1] - corners[0]).cross(&(corners[2] - corners[0]));
            assert!(normals.iter().all(|n| n.dot(&geometric) > 0.0));
        }
    }

    #[test]
    fn inside_out_shells_with_t_junctions_are_still_turned() {
        // The box inside out, with its top face split so that its edges meet
        // the side faces' edges in T-junctions (no shared triangle edges
        // there), as plane faces that drop collinear boundary samples do.
        let box_ = crate::entities::acis::primitives::build_box([0.0; 3], 40.0, 20.0, 10.0);
        let mut tess = tessellate_with_tolerance(&box_, Some(0.05));
        let mut triangles = Vec::new();
        let mut normals = Vec::new();
        for (corners, n) in tess.triangles.as_chunks::<3>().0.iter().zip(tess.normals.as_chunks::<3>().0.iter()) {
            if corners.iter().all(|p| (p.z - 5.0).abs() < 1e-9) {
                // Split each top triangle at its edge midpoints.
                let [a, b, c] = [corners[0], corners[1], corners[2]];
                let (ab, bc, ca) = ((a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5);
                for t in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
                    triangles.extend(t);
                    normals.extend([n[0]; 3]);
                }
            } else {
                triangles.extend_from_slice(corners);
                normals.extend_from_slice(n);
            }
        }
        tess.triangles = triangles;
        tess.normals = normals;
        tess.face_ranges = vec![(0, tess.triangles.len() / 3, false), (0, 0, false), (0, 1, false)];
        for (corners, normals) in tess
            .triangles
            .as_chunks_mut::<3>().0.iter_mut()
            .zip(tess.normals.as_chunks_mut::<3>().0.iter_mut())
        {
            corners.swap(1, 2);
            normals.swap(1, 2);
            for normal in normals {
                *normal = *normal * -1.0;
            }
        }
        orient_closed_shell(&mut tess);
        assert!((signed_volume(&tess) - 8000.0).abs() < 1e-6, "{}", signed_volume(&tess));
    }

    #[test]
    fn inside_out_tubes_with_open_ends_are_turned_outward() {
        // A long square tube, inside out, without its end caps (like a rack's
        // wire whose end faces were lost): its signed volume says nothing,
        // yet every face plainly points into the material.
        let box_ = crate::entities::acis::primitives::build_box([0.0; 3], 200.0, 4.0, 4.0);
        let mut tess = tessellate_with_tolerance(&box_, Some(0.05));
        let mut triangles = Vec::new();
        let mut normals = Vec::new();
        for (corners, n) in tess.triangles.as_chunks::<3>().0.iter().zip(tess.normals.as_chunks::<3>().0.iter()) {
            if corners.iter().all(|p| (p.x.abs() - 100.0).abs() < 1e-9) {
                continue;
            }
            triangles.extend([corners[0], corners[2], corners[1]]);
            normals.extend([n[0] * -1.0, n[2] * -1.0, n[1] * -1.0]);
        }
        let count = triangles.len() / 3;
        tess.triangles = triangles;
        tess.normals = normals;
        tess.face_ranges = vec![(0, count / 2, false), (count / 2, count, false)];
        orient_closed_shell(&mut tess);
        for (corners, normals) in tess.triangles.as_chunks::<3>().0.iter().zip(tess.normals.as_chunks::<3>().0.iter()) {
            let centroid = (corners[0] + corners[1] + corners[2]) / 3.0;
            let outward = Vector3::new(0.0, centroid.y, centroid.z);
            let geometric = (corners[1] - corners[0]).cross(&(corners[2] - corners[0]));
            assert!(geometric.dot(&outward) > 0.0, "a side still faces in");
            assert!(normals.iter().all(|n| n.dot(&outward) > 0.0));
        }
    }

    #[test]
    fn open_sheets_keep_their_winding() {
        // A single square face: no enclosed volume, nothing to turn.
        let mut tess = Tessellation::new();
        let (a, b, c, d) = (
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(1.0, 0.0, 0.0),
            Vector3::new(1.0, 1.0, 0.0),
            Vector3::new(0.0, 1.0, 0.0),
        );
        let down = Vector3::new(0.0, 0.0, -1.0);
        tess.triangles.extend([a, c, b, a, d, c]);
        tess.normals.extend([down; 6]);
        let before = tess.triangles.clone();
        orient_closed_shell(&mut tess);
        assert_eq!(tess.triangles, before);
    }

    #[test]
    fn torus_band_with_a_hole_is_faceted_around_the_hole() {
        // A band all the way round a torus (R 6, r 1.5) between v 0.2 and
        // 1.1, with a round hole in it, like the oven door handle ends.
        let mut sat = SatDocument::new_body();
        let index = sat.add_torus_surface([0.0; 3], [0.0, 0.0, 1.0], 6.0, 1.5, [1.0, 0.0, 0.0]);
        let place = Placement::from_document(&sat);
        let torus = SatTorusSurface::from_record(
            sat.records.iter().find(|r| r.index == index).unwrap(),
        )
        .unwrap();
        let at = |u: f64, v: f64| {
            let radius = 6.0 + 1.5 * v.cos();
            Vector3::new(radius * u.cos(), radius * u.sin(), 1.5 * v.sin())
        };
        let (v0, v1) = (0.2, 1.1);
        let samples = 96;
        let lower = (0..samples)
            .map(|i| at(TAU * i as f64 / samples as f64, v0))
            .collect::<Vec<_>>();
        let upper = (0..samples)
            .rev()
            .map(|i| at(TAU * i as f64 / samples as f64, v1))
            .collect::<Vec<_>>();
        let (hu, hv, hr) = (1.5, 0.65, 0.2);
        let hole = (0..48)
            .rev()
            .map(|i| {
                let a = TAU * i as f64 / 48.0;
                at(hu + hr * a.cos(), hv + hr * a.sin())
            })
            .collect::<Vec<_>>();
        let mut tess = Tessellation::new();
        facet_trimmed_torus(&torus, &[lower, upper, hole], Sense::Forward, &place, 0.05, &mut tess);
        assert!(!tess.triangles.is_empty(), "the face was dropped");
        // Covered once: the triangles' parameter area is the band less the
        // hole, with no overlap and no gap.
        let angles = |p: Vector3| {
            let rho = (p.x * p.x + p.y * p.y).sqrt();
            (p.y.atan2(p.x), p.z.atan2(rho - 6.0))
        };
        let mut parameter_area = 0.0;
        for triangle in tess.triangles.as_chunks::<3>().0 {
            let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(angles);
            let (b, c) = ((unwrap_angle(b.0, a.0), b.1), (unwrap_angle(c.0, a.0), c.1));
            parameter_area += ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / 2.0;
            // Every triangle lies on the torus within a few chord tolerances
            // (boundary chords are never split).
            let centroid = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
            let rho = (centroid.x * centroid.x + centroid.y * centroid.y).sqrt();
            let off = ((rho - 6.0).hypot(centroid.z) - 1.5).abs();
            assert!(off < 0.15, "triangle {off} off the torus");
            assert!(
                (centroid - at(hu, hv)).length() > 0.15,
                "triangle in the hole"
            );
        }
        let expected = TAU * (v1 - v0) - PI * hr * hr;
        assert!(
            (parameter_area - expected).abs() < expected * 0.005,
            "covers {parameter_area}, expected {expected}"
        );
    }

    /// An edge along the diagonal of a twisted bilinear patch (z = u v / 20),
    /// on an intcurve this reader cannot decode (no fitted spline saved),
    /// with the diagonal as its p-curve on the patch.
    fn unreadable_intcurve_on_twisted_patch() -> SatDocument {
        use crate::entities::acis::{SatPointer, SatToken, Sidedness};
        let ptr = SatPointer::new;
        let mut sat = SatDocument::new_body();
        let surface = sat.add_spline_surface(
            false,
            false,
            1,
            1,
            false,
            false,
            &[(0.0, 2), (10.0, 2)],
            &[(0.0, 2), (10.0, 2)],
            &[
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [10.0, 10.0, 5.0],
            ],
            None,
            1.0e-9,
        );
        let curve = sat.add_spline_curve(
            false,
            1,
            false,
            &[(0.0, 2), (1.0, 2)],
            &[[0.0, 0.0, 0.0], [10.0, 10.0, 5.0]],
            None,
            1.0e-9,
        );
        let record = sat.record_mut(curve as usize).unwrap();
        record.tokens = vec![
            SatToken::Pointer(SatPointer::NULL),
            SatToken::Ident("forward".into()),
            SatToken::Ident("{".into()),
            SatToken::Ident("exact_int_cur".into()),
            SatToken::Ident("nullbs".into()),
            SatToken::Ident("}".into()),
        ];
        let p0 = sat.add_point(0.0, 0.0, 0.0);
        let p1 = sat.add_point(10.0, 10.0, 5.0);
        let v0 = sat.add_vertex(SatPointer::NULL, ptr(p0));
        let v1 = sat.add_vertex(SatPointer::NULL, ptr(p1));
        let edge = sat.add_edge(ptr(v0), 0.0, ptr(v1), 0.0, SatPointer::NULL, ptr(curve), Sense::Forward);
        let pcurve = sat.add_pcurve(
            false,
            1,
            false,
            &[(0.0, 2), (1.0, 2)],
            &[[0.0, 0.0], [10.0, 10.0]],
            None,
            1.0e-9,
            surface,
            (0.0, 0.0),
        );
        let base = sat.records.len() as i32;
        let (coedge, loop_index, face) = (base, base + 1, base + 2);
        let index = sat.add_coedge(
            ptr(coedge),
            ptr(coedge),
            SatPointer::NULL,
            ptr(edge),
            Sense::Forward,
            ptr(loop_index),
        );
        let record = sat.record_mut(index as usize).unwrap();
        *record.tokens.last_mut().unwrap() = SatToken::Pointer(ptr(pcurve));
        sat.add_loop(SatPointer::NULL, ptr(coedge), ptr(face));
        sat.add_face(
            SatPointer::NULL,
            ptr(loop_index),
            SatPointer::NULL,
            ptr(surface),
            Sense::Forward,
            Sidedness::Single,
        );
        sat
    }

    #[test]
    fn unreadable_intcurves_follow_their_pcurve_on_a_neighbouring_face() {
        let mut document = unreadable_intcurve_on_twisted_patch();
        let edge_record = document
            .records
            .iter()
            .find(|r| r.is_a("edge"))
            .unwrap()
            .clone();
        // Point the edge at its coedge, as complete B-rep links do.
        let coedge = document.records.iter().find(|r| r.is_a("coedge")).unwrap().index;
        let edge_index = edge_record.index as usize;
        document.record_mut(edge_index).unwrap().tokens[5] =
            crate::entities::acis::SatToken::Pointer(crate::entities::acis::SatPointer::new(coedge));
        let edge = crate::entities::acis::SatEdge::from_record(
            document.records.iter().find(|r| r.index as usize == edge_index).unwrap(),
        )
        .unwrap();
        let samples = sample_edge(&document, &edge, 0.01);
        assert!(samples.len() > 2, "{samples:?}");
        assert!((samples[0] - Vector3::new(0.0, 0.0, 0.0)).length() < 1e-9);
        assert!((*samples.last().unwrap() - Vector3::new(10.0, 10.0, 5.0)).length() < 1e-9);
        for point in &samples {
            // On the patch: z = x y / 20.
            assert!((point.z - point.x * point.y / 20.0).abs() < 1e-6, "{point:?}");
        }
    }

    #[test]
    fn faces_on_unreadable_surfaces_are_filled_from_their_boundary() {
        let document = box_with_unreadable_top();
        let tess = tessellate_with_tolerance(&document, Some(0.05));
        // The top face is not a hole: the box keeps its full area.
        let area = total_area(&tess);
        let expected = 2.0 * (40.0 * 20.0 + 40.0 * 10.0 + 20.0 * 10.0);
        assert!((area - expected).abs() < 1e-6, "area {area} vs {expected}");
        // And it faces outward, up, like the plane it replaced.
        let mut up = 0.0;
        for (corners, normals) in tess
            .triangles
            .as_chunks::<3>().0.iter()
            .zip(tess.normals.as_chunks::<3>().0.iter())
        {
            if corners.iter().all(|p| (p.z - 5.0).abs() < 1e-9) {
                let geometric = (corners[1] - corners[0]).cross(&(corners[2] - corners[0]));
                assert!(geometric.z > 0.0, "top triangle winds downward");
                assert!(normals.iter().all(|n| n.z > 0.99), "{normals:?}");
                up += geometric.z * 0.5;
            }
        }
        assert!((up - 800.0).abs() < 1e-6, "top area {up}");
    }

    #[test]
    fn reversed_edges_sample_their_own_curve_span_backwards() {
        for document in [
            crate::entities::acis::primitives::build_box([1.0, 2.0, 3.0], 50.0, 20.0, 10.0),
            crate::entities::acis::primitives::build_cylinder([5.0, -3.0, 1.0], 12.0, 30.0),
        ] {
            let forward = edge_samples(&document);
            let reversed = edge_samples(&with_reversed_edges(document));
            assert_eq!(forward.len(), reversed.len());
            for (expected, actual) in forward.iter().zip(&reversed) {
                let mut expected = expected.clone();
                expected.reverse();
                assert_eq!(expected.len(), actual.len());
                for (e, a) in expected.iter().zip(actual) {
                    assert!((*e - *a).length() < 1e-6, "{e:?} vs {a:?}");
                }
            }
        }
    }

    /// The same body with every edge's parameter range set to 0..0. The SAB
    /// reader pads ACIS 4.00 edges this way (window drawings read with
    /// a 4.0 header and `0.0` in both parameter slots).
    fn with_zero_edge_ranges(mut document: SatDocument) -> SatDocument {
        use crate::entities::acis::SatToken;
        for record in &mut document.records {
            if record.is_a("edge") {
                for slot in [2, 4] {
                    if let Some(token @ SatToken::Float(_)) = record.tokens.get_mut(slot) {
                        *token = SatToken::Float(0.0);
                    }
                }
            }
        }
        document
    }

    /// A 0..0 range between two distinct vertices is no range: every edge
    /// sampled to one point, so a rectangle faceted as one triangle and
    /// window frames as spikes.
    #[test]
    fn zero_edge_ranges_facet_like_stored_ones() {
        let area = |triangles: &[Vector3]| -> f64 {
            triangles
                .as_chunks::<3>().0.iter()
                .map(|t| (t[1] - t[0]).cross(&(t[2] - t[0])).length() / 2.0)
                .sum()
        };
        for (name, document) in [
            (
                "box",
                crate::entities::acis::primitives::build_box([1.0, 2.0, 3.0], 50.0, 0.4, 108.0),
            ),
            (
                "wedge",
                crate::entities::acis::primitives::build_wedge([0.0, 0.0, 0.0], 40.0, 20.0, 10.0),
            ),
            (
                "cylinder",
                crate::entities::acis::primitives::build_cylinder([5.0, -3.0, 2.0], 10.0, 30.0),
            ),
        ] {
            let stored = tessellate(&document);
            let zeroed = tessellate(&with_zero_edge_ranges(document));
            assert_eq!(
                zeroed.triangles.len(),
                stored.triangles.len(),
                "{name}: triangle count"
            );
            let (a, b) = (area(&zeroed.triangles), area(&stored.triangles));
            assert!((a - b).abs() <= b * 1e-9, "{name}: area {a} vs {b}");
        }
    }

    /// The same body with its edges in the ACIS 4.00 layout, `edge $attrib
    /// $start_vertex $end_vertex $coedge $curve sense`: no parameter range.
    /// Some window drawings are such files (ODA "ACIS 4.00" SAB).
    fn with_v400_edges(mut document: SatDocument) -> SatDocument {
        for record in &mut document.records {
            if record.is_a("edge") && record.token_pointer(2).is_none() {
                let tokens = std::mem::take(&mut record.tokens);
                record.tokens = [0, 1, 3, 5, 6, 7]
                    .into_iter()
                    .filter_map(|index| tokens.get(index).cloned())
                    .collect();
            }
        }
        document
    }

    #[test]
    fn v400_edges_resolve_their_vertices_and_curve() {
        let document = with_v400_edges(crate::entities::acis::primitives::build_box(
            [1.0, 2.0, 3.0],
            50.0,
            0.4,
            108.0,
        ));
        let mut edges = 0;
        for record in &document.records {
            let Some(edge) = crate::entities::acis::SatEdge::from_record(record) else {
                continue;
            };
            edges += 1;
            for vertex in [edge.start_vertex(), edge.end_vertex()] {
                assert!(
                    document.resolve(vertex).is_some_and(|r| r.is_a("vertex")),
                    "vertex pointer of a v400 edge"
                );
            }
            assert!(
                document
                    .resolve(edge.curve())
                    .is_some_and(|r| r.is_a("straight-curve")),
                "curve pointer of a v400 edge"
            );
            assert!(
                document
                    .resolve(edge.coedge())
                    .is_some_and(|r| r.is_a("coedge")),
                "coedge pointer of a v400 edge"
            );
        }
        assert_eq!(edges, 12);
    }

    /// Without a parameter range every edge collapsed to one point: a
    /// rectangle became one triangle, and larger faces became spikes far
    /// outside the solid (the window drawings).
    #[test]
    fn v400_edges_facet_like_modern_ones() {
        let area = |triangles: &[Vector3]| -> f64 {
            triangles
                .as_chunks::<3>().0.iter()
                .map(|t| (t[1] - t[0]).cross(&(t[2] - t[0])).length() / 2.0)
                .sum()
        };
        let bounds = |triangles: &[Vector3]| {
            triangles
                .iter()
                .fold(([f64::MAX; 3], [f64::MIN; 3]), |(lo, hi), p| {
                    (
                        [lo[0].min(p.x), lo[1].min(p.y), lo[2].min(p.z)],
                        [hi[0].max(p.x), hi[1].max(p.y), hi[2].max(p.z)],
                    )
                })
        };
        for (name, document) in [
            (
                "box",
                crate::entities::acis::primitives::build_box([1.0, 2.0, 3.0], 50.0, 0.4, 108.0),
            ),
            (
                "cylinder",
                crate::entities::acis::primitives::build_cylinder([5.0, -3.0, 2.0], 10.0, 30.0),
            ),
        ] {
            let modern = tessellate(&document);
            let old = tessellate(&with_v400_edges(document));
            assert_eq!(
                old.triangles.len(),
                modern.triangles.len(),
                "{name}: triangle count"
            );
            let (a, b) = (area(&old.triangles), area(&modern.triangles));
            assert!((a - b).abs() <= b * 1e-9, "{name}: area {a} vs {b}");
            let ((lo, hi), (mlo, mhi)) = (bounds(&old.triangles), bounds(&modern.triangles));
            for k in 0..3 {
                assert!(
                    (lo[k] - mlo[k]).abs() < 1e-9 && (hi[k] - mhi[k]).abs() < 1e-9,
                    "{name}: bounds"
                );
            }
        }
    }

    #[test]
    fn full_torus_isoline_curves_are_analytic_and_on_the_surface() {
        let document = crate::entities::acis::primitives::build_torus([0.0; 3], 6.0, 1.5);
        let tess = tessellate(&document);
        assert!(
            tess.isolines.is_empty(),
            "torus still samples parameter lines"
        );
        assert_eq!(tess.isoline_curves.len(), 8);
        for curve in &tess.isoline_curves {
            let super::super::scene::Curve::Elliptic {
                center,
                u,
                v,
                start,
                sweep,
            } = curve
            else {
                panic!("torus isoline is not analytic: {curve:?}");
            };
            assert_eq!(*start, 0.0);
            assert!((*sweep - TAU).abs() < 1e-9);
            for step in 0..16 {
                let t = TAU * step as f64 / 16.0;
                let point = *center + *u * t.cos() + *v * t.sin();
                let radial = point.x.hypot(point.y);
                let tube = (radial - 6.0).hypot(point.z);
                assert!(
                    (tube - 1.5).abs() < 1e-9,
                    "isoline off the torus: {point:?}"
                );
            }
        }
    }

    fn bilinear_patch() -> SatBSplineSurface {
        SatBSplineSurface {
            rational: false,
            degree_u: 1,
            degree_v: 1,
            u_closure: None,
            v_closure: None,
            u_singularity: None,
            v_singularity: None,
            u_knots: vec![0.0, 0.0, 1.0, 1.0],
            v_knots: vec![0.0, 0.0, 1.0, 1.0],
            control_count_u: 2,
            control_count_v: 2,
            control_points: vec![
                [0.0, 0.0, 0.0, 1.0],
                [4.0, 0.0, 0.0, 1.0],
                [0.0, 4.0, 0.0, 1.0],
                [4.0, 4.0, 2.0, 1.0],
            ],
            fit_tolerance: None,
        }
    }

    #[test]
    fn spline_isocurve_extracts_an_exact_parameter_line() {
        let document = SatDocument::new_body();
        let place = Placement::from_document(&document);
        let patch = bilinear_patch();
        let (degree, points, _weights, _knots) =
            spline_isocurve(&patch, 0.5, true, &place).expect("U isocurve");
        assert_eq!(degree, 1);
        assert_eq!(points.len(), 2);
        assert!((points[0] - Vector3::new(0.0, 2.0, 0.0)).length() < 1e-9);
        assert!((points[1] - Vector3::new(4.0, 2.0, 1.0)).length() < 1e-9);
    }

    #[test]
    fn spline_faces_emit_analytic_isocurves_instead_of_polylines() {
        let document = SatDocument::new_body();
        let place = Placement::from_document(&document);
        let mut tess = Tessellation::new();
        facet_spline(&bilinear_patch(), Sense::Forward, &place, 1e-3, &mut tess);
        assert!(!tess.triangles.is_empty());
        assert!(
            tess.isolines.is_empty(),
            "spline still samples parameter lines"
        );
        assert!(!tess.isoline_curves.is_empty());
    }

    #[test]
    fn torus_band_preserves_shared_boundary_chords() {
        let mut document = SatDocument::new_body();
        let index =
            document.add_torus_surface([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 4.0, 1.0, [1.0, 0.0, 0.0]);
        let torus = SatTorusSurface::from_record(document.record(index as usize).unwrap()).unwrap();
        // Different sampling densities and starting angles force added grid
        // columns and a seam point between existing samples on the second ring.
        let loops = [(0.2_f64, 17, 0.0), (1.0_f64, 23, 0.11)]
            .into_iter()
            .map(|(v, count, offset)| {
                (0..count)
                    .map(|index| {
                        let u = offset + TAU * index as f64 / count as f64;
                        Vector3::new(
                            (4.0 + v.cos()) * u.cos(),
                            (4.0 + v.cos()) * u.sin(),
                            v.sin(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let mut tess = Tessellation::new();
        facet_trimmed_torus(
            &torus,
            &loops,
            Sense::Forward,
            &Placement::from_document(&document),
            0.005,
            &mut tess,
        );
        assert!(!tess.triangles.is_empty());
        for ring in &loops {
            let boundary = tess
                .triangles
                .iter()
                .filter(|p| (p.z - ring[0].z).abs() < 1e-10)
                .collect::<Vec<_>>();
            assert!(boundary.len() > ring.len());
            for point in boundary {
                assert!(
                    ring.iter().enumerate().any(|(index, &a)| {
                        let b = ring[(index + 1) % ring.len()];
                        let edge = b - a;
                        let t = ((*point - a).dot(&edge) / edge.length_squared()).clamp(0.0, 1.0);
                        (*point - a - edge * t).length() < 1e-10
                    }),
                    "fillet boundary left the shared edge chord: {point:?}"
                );
            }
            for point in ring {
                assert!(tess
                    .triangles
                    .iter()
                    .any(|p| (*p - *point).length() < 1e-10));
            }
        }
    }

    #[test]
    fn trimmed_torus_with_negative_minor_radius_keeps_normals_outward() {
        // ACIS may store a torus with a negative minor radius: the same tube,
        // traversed with the opposite surface normal. The sampled geometry is
        // unchanged, but every analytic normal must follow the stored sign.
        let mut document = SatDocument::new_body();
        let index =
            document.add_torus_surface([0.0; 3], [0.0, 0.0, 1.0], 4.0, -1.0, [1.0, 0.0, 0.0]);
        let place = Placement::from_document(&document);
        let torus = SatTorusSurface::from_record(
            document.records.iter().find(|record| record.index == index).unwrap(),
        )
        .unwrap();
        let at = |u: f64, v: f64| {
            let radial = Vector3::new(u.cos(), u.sin(), 0.0);
            radial * (4.0 + v.cos()) + Vector3::UNIT_Z * v.sin()
        };
        let samples = 64;
        let ring = |v: f64| {
            (0..samples)
                .map(|step| at(TAU * step as f64 / samples as f64, v))
                .collect::<Vec<_>>()
        };
        let mut tess = Tessellation::new();
        facet_trimmed_torus(
            &torus,
            &[ring(0.4), ring(-0.4)],
            Sense::Forward,
            &place,
            0.05,
            &mut tess,
        );
        assert!(!tess.triangles.is_empty(), "negative-minor band emitted no triangles");
        orient_triangles(&mut tess);
        for (corners, normals) in tess
            .triangles
            .as_chunks::<3>().0.iter()
            .zip(tess.normals.as_chunks::<3>().0.iter())
        {
            let centroid = (corners[0] + corners[1] + corners[2]) / 3.0;
            let u = centroid.y.atan2(centroid.x);
            let radial = Vector3::new(u.cos(), u.sin(), 0.0);
            let v = centroid.z.atan2(centroid.x.hypot(centroid.y) - 4.0);
            // The stored minor radius is -1: outward is the negative of the
            // positive-radius analytic normal at the same sampled parameter.
            let outward = (radial * v.cos() + Vector3::UNIT_Z * v.sin()) * -1.0;
            let geometric = (corners[1] - corners[0]).cross(&(corners[2] - corners[0]));
            assert!(
                geometric.dot(&outward) > 0.0,
                "negative-minor torus triangle still winds inward"
            );
            for normal in normals {
                assert!(
                    normal.dot(&outward) > 0.0,
                    "negative-minor torus vertex normal still points inward"
                );
            }
        }
    }

    #[test]
    fn cone_surface_with_negative_cos_half_flips_its_normal() {
        // BricsCAD encodes bore cylinders as cone-surface with
        // cos(half_angle) = -1: same geometry, opposite surface normal.
        let frame = ConeFrame {
            center: Vector3::ZERO,
            axis: Vector3::UNIT_Z,
            major: Vector3::UNIT_X * 2.0,
            minor: Vector3::UNIT_Y * 2.0,
            sin_half: 0.0,
            cos_half: -1.0,
            radius: 2.0,
        };
        let point = frame.point_at(0.0, 0.0);
        let normal = frame.normal_at(point, false);
        assert!(
            normal.dot(&Vector3::UNIT_X) < 0.0,
            "cos_half = -1 did not flip the cone/cylinder normal: {normal:?}"
        );
    }

    #[test]
    fn trimmed_torus_half_band_is_faceted_on_the_side_its_loops_bound() {
        // A half-torus band (like a U-bolt bend) between two minor-circle trim
        // loops at u = 0 and u = pi. Both loops together bound two possible
        // bands: the +Z half and its mirror. ACIS stores the +Z half as a
        // forward-walking loop at u = pi and a backward-walking loop at u = 0.
        // The emitter must pick the +Z band; before the fix it silently picked
        // the mirror band, placing the whole bend on the wrong side.
        let mut sat = SatDocument::new_body();
        let index = sat.add_torus_surface([0.0; 3], [0.0, -1.0, 0.0], 53.0, 6.0, [1.0, 0.0, 0.0]);
        let place = Placement::from_document(&sat);
        let torus = SatTorusSurface::from_record(
            sat.records.iter().find(|record| record.index == index).unwrap(),
        )
        .unwrap();
        let at = |u: f64, v: f64| {
            let radial = 53.0 + 6.0 * v.cos();
            Vector3::new(radial * u.cos(), -6.0 * v.sin(), radial * u.sin())
        };
        let samples = 64;
        let forward = (0..samples)
            .map(|index| at(PI, TAU * index as f64 / samples as f64))
            .collect::<Vec<_>>();
        let backward = (0..samples)
            .rev()
            .map(|index| at(0.0, TAU * index as f64 / samples as f64))
            .collect::<Vec<_>>();
        let mut tess = Tessellation::new();
        facet_trimmed_torus(&torus, &[forward, backward], Sense::Forward, &place, 0.05, &mut tess);
        assert!(!tess.triangles.is_empty());
        let count = tess.triangles.len() as f64;
        let mean_z = tess
            .triangles
            .iter()
            .map(|point| point.z)
            .sum::<f64>()
            / count;
        assert!(
            mean_z > 10.0,
            "half-torus band was tessellated on the mirror side (mean z {mean_z})"
        );
    }

    #[test]
    fn trimmed_cylinder_loop_triangulates_on_its_surface() {
        let frame = ConeFrame {
            center: Vector3::ZERO,
            axis: Vector3::UNIT_Z,
            major: Vector3::UNIT_X * 2.0,
            minor: Vector3::UNIT_Y * 2.0,
            sin_half: 0.0,
            cos_half: 1.0,
            radius: 2.0,
        };
        let mut boundary = (0..=16)
            .map(|step| frame.point_at(PI * 0.5 * step as f64 / 16.0, 0.0))
            .collect::<Vec<_>>();
        boundary.extend((1..=16).map(|step| frame.point_at(PI * 0.5, 5.0 * step as f64 / 16.0)));
        boundary.extend(
            (1..=16).map(|step| frame.point_at(PI * 0.5 * (1.0 - step as f64 / 16.0), 5.0)),
        );

        let tolerance = 0.005;
        let (triangles, normals) =
            triangulate_cone_loop(&boundary, &frame, false, tolerance).unwrap();
        assert!(!triangles.is_empty());
        assert_eq!(triangles.len(), normals.len());
        for (triangle, normal) in triangles.as_chunks::<3>().0.iter().zip(normals.as_chunks::<3>().0.iter()) {
            let center = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
            let radius = center.x.hypot(center.y);
            assert!(
                radius > 1.8,
                "triangle collapsed into the cylinder: {center:?}"
            );
            let uv = triangle
                .iter()
                .map(|point| (frame.angle(*point), frame.height(*point)))
                .collect::<Vec<_>>();
            let surface_center = frame.point_at(
                uv.iter().map(|point| point.0).sum::<f64>() / 3.0,
                uv.iter().map(|point| point.1).sum::<f64>() / 3.0,
            );
            assert!(
                (surface_center - center).length() <= tolerance * 1.01,
                "triangle exceeds surface tolerance: {:?}",
                (surface_center - center).length()
            );
            for (point, normal) in triangle.iter().zip(normal) {
                let radial = unit(Vector3::new(point.x, point.y, 0.0)).unwrap();
                assert!(
                    radial.dot(normal) > 0.99,
                    "inward cylinder normal: {normal:?}"
                );
            }
        }
    }

    #[test]
    fn rotated_closed_cylinder_rings_are_monotonic_and_do_not_cross() {
        let frame = ConeFrame {
            center: Vector3::ZERO,
            axis: Vector3::UNIT_Z,
            major: Vector3::UNIT_X * 5.0,
            minor: Vector3::UNIT_Y * 5.0,
            sin_half: 0.0,
            cos_half: 1.0,
            radius: 5.0,
        };
        let ring = |offset: f64, count: usize, height: f64| {
            (0..count)
                .map(|index| frame.point_at(offset + TAU * index as f64 / count as f64, height))
                .collect::<Vec<_>>()
        };
        let mut tess = Tessellation::new();
        push_ruled(
            &ring(0.0, 24, 0.0),
            &ring(PI, 37, 10.0),
            &frame,
            false,
            &mut tess,
        );
        assert!(!tess.triangles.is_empty());
        for triangle in tess.triangles.as_chunks::<3>().0 {
            let first = frame.angle(triangle[0]);
            let angles = triangle
                .iter()
                .map(|point| unwrap_angle(frame.angle(*point), first))
                .collect::<Vec<_>>();
            let covered = angles.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - angles.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(covered < PI, "crossed cylinder triangle: {triangle:?}");
        }
    }

    #[test]
    fn cone_angle_inverts_an_elliptical_frame() {
        let frame = ConeFrame {
            center: Vector3::ZERO,
            axis: Vector3::UNIT_Z,
            major: Vector3::UNIT_X * 4.0,
            minor: Vector3::UNIT_Y * 0.7,
            sin_half: 0.0,
            cos_half: 1.0,
            radius: 4.0,
        };
        let expected = 1.23;
        let point = frame.point_at(expected, 2.0);
        assert!((frame.angle(point) - expected).abs() < 1e-12);
    }

    #[test]
    fn planar_face_accepts_holes_before_the_outer_loop() {
        // ACIS loop records do not guarantee that the exterior loop appears
        // first. Earcut requires that order in its flattened input.
        let hole = vec![
            Vector3::new(-1.0, -1.0, 0.0),
            Vector3::new(1.0, -1.0, 0.0),
            Vector3::new(1.0, 1.0, 0.0),
            Vector3::new(-1.0, 1.0, 0.0),
        ];
        let outer = vec![
            Vector3::new(-5.0, -5.0, 0.0),
            Vector3::new(5.0, -5.0, 0.0),
            Vector3::new(5.0, 5.0, 0.0),
            Vector3::new(-5.0, 5.0, 0.0),
        ];
        let (triangles, normals) = triangulate_plane(&[hole, outer], Vector3::UNIT_Z);
        assert!(!triangles.is_empty());
        assert_eq!(triangles.len(), normals.len());
        assert!(triangles.as_chunks::<3>().0.iter().all(|triangle| {
            let center = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
            center.x.abs() > 1.0 || center.y.abs() > 1.0
        }));
    }

    /// A 10 mm cube as a planar body, with one edge's curve and parameters
    /// replaced. Returns the document and that edge's two vertices.
    ///
    /// The replaced edge is the second edge record: (3, 2) of the bottom face.
    /// It is not the first coedge of that face's loop, so the loop already
    /// holds points when it is reached, which is where an empty sample used
    /// to be indexed.
    fn cube_with_replaced_edge(
        curve: impl FnOnce(&mut SatDocument, Vector3, Vector3) -> i32,
        start_param: f64,
        end_param: f64,
    ) -> (SatDocument, Vector3, Vector3) {
        use crate::entities::acis::{SatEdge, SatPointer, SatToken};
        let vertices = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 10.0, 10.0],
            [0.0, 10.0, 10.0],
        ];
        let faces = vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ];
        let mut sat =
            crate::entities::acis::primitives::build_planar_body(&vertices, &faces).unwrap();
        let edge_index = sat
            .records
            .iter()
            .enumerate()
            .filter(|(_, record)| record.entity_type == "edge")
            .nth(1)
            .map(|(index, _)| index)
            .unwrap();
        let (start, end) = {
            let edge = SatEdge::from_record(&sat.records[edge_index]).unwrap();
            (
                vertex_point(&sat, edge.start_vertex()).unwrap(),
                vertex_point(&sat, edge.end_vertex()).unwrap(),
            )
        };
        let curve = curve(&mut sat, start, end);
        let record = sat.record_mut(edge_index).unwrap();
        record.tokens[2] = SatToken::Float(start_param);
        record.tokens[4] = SatToken::Float(end_param);
        record.tokens[6] = SatToken::Pointer(SatPointer::new(curve));
        (sat, start, end)
    }

    fn total_area(tess: &Tessellation) -> f64 {
        tess.triangles
            .as_chunks::<3>().0.iter()
            .map(|triangle| triangle_area(&triangle[0], &triangle[1], &triangle[2]))
            .sum()
    }

    /// Exact B-spline on the straight segment from `start` to `end`, offset by
    /// `offset`, with the parameter domain [0, 1].
    fn segment_spline(sat: &mut SatDocument, start: Vector3, end: Vector3, offset: Vector3) -> i32 {
        let a = start + offset;
        let b = end + offset;
        let middle = (a + b) * 0.5;
        sat.add_spline_curve(
            false,
            2,
            false,
            &[(0.0, 3), (1.0, 3)],
            &[
                [a.x, a.y, a.z],
                [middle.x, middle.y, middle.z],
                [b.x, b.y, b.z],
            ],
            None,
            1.0e-9,
        )
    }

    /// A cylinder whose side face is one loop of four coedges: bottom circle,
    /// seam up, top circle, seam down. Open CAD Studio and other modelers
    /// write cylinders this way; `build_cylinder` uses two ring loops.
    fn seamed_cylinder(radius: f64, height: f64) -> SatDocument {
        use crate::entities::acis::{SatPointer, SatToken, Sidedness};
        let ptr = SatPointer::new;
        let tau = TAU;
        let mut sat = SatDocument::new_body();
        let p0 = sat.add_point(radius, 0.0, 0.0);
        let p1 = sat.add_point(radius, 0.0, height);
        let surf_bot = sat.add_plane_surface([0.0; 3], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
        let surf_top = sat.add_plane_surface([0.0, 0.0, height], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let surf_side =
            sat.add_cone_surface([0.0; 3], [0.0, 0.0, 1.0], [radius, 0.0, 0.0], 1.0, 1.0, 0.0);
        let crv_bot = sat.add_ellipse_curve([0.0; 3], [0.0, 0.0, -1.0], [radius, 0.0, 0.0], 1.0);
        let crv_top =
            sat.add_ellipse_curve([0.0, 0.0, height], [0.0, 0.0, 1.0], [radius, 0.0, 0.0], 1.0);
        let crv_seam = sat.add_straight_curve([radius, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let v0 = sat.add_vertex(SatPointer::NULL, ptr(p0));
        let v1 = sat.add_vertex(SatPointer::NULL, ptr(p1));
        let e_bot = sat.add_edge(
            ptr(v0),
            0.0,
            ptr(v0),
            tau,
            SatPointer::NULL,
            ptr(crv_bot),
            Sense::Forward,
        );
        let e_top = sat.add_edge(
            ptr(v1),
            0.0,
            ptr(v1),
            tau,
            SatPointer::NULL,
            ptr(crv_top),
            Sense::Forward,
        );
        let e_seam = sat.add_edge(
            ptr(v0),
            0.0,
            ptr(v1),
            height,
            SatPointer::NULL,
            ptr(crv_seam),
            Sense::Forward,
        );
        let base = sat.records.len() as i32;
        let co = |i: i32| ptr(base + i);
        let loop_base = base + 6;
        let face_base = base + 9;
        let shell = base + 12;
        let lump = base + 13;
        // Caps: one single-coedge loop each.
        sat.add_coedge(
            co(0),
            co(0),
            co(2),
            ptr(e_bot),
            Sense::Forward,
            ptr(loop_base),
        );
        sat.add_coedge(
            co(1),
            co(1),
            co(4),
            ptr(e_top),
            Sense::Forward,
            ptr(loop_base + 1),
        );
        // Side: bottom circle, seam up, top circle, seam down.
        sat.add_coedge(
            co(3),
            co(5),
            co(0),
            ptr(e_bot),
            Sense::Reversed,
            ptr(loop_base + 2),
        );
        sat.add_coedge(
            co(4),
            co(2),
            co(5),
            ptr(e_seam),
            Sense::Forward,
            ptr(loop_base + 2),
        );
        sat.add_coedge(
            co(5),
            co(3),
            co(1),
            ptr(e_top),
            Sense::Reversed,
            ptr(loop_base + 2),
        );
        sat.add_coedge(
            co(2),
            co(4),
            co(3),
            ptr(e_seam),
            Sense::Reversed,
            ptr(loop_base + 2),
        );
        sat.add_loop(SatPointer::NULL, co(0), ptr(face_base));
        sat.add_loop(SatPointer::NULL, co(1), ptr(face_base + 1));
        sat.add_loop(SatPointer::NULL, co(2), ptr(face_base + 2));
        for (index, surface) in [surf_bot, surf_top, surf_side].into_iter().enumerate() {
            let next = if index < 2 {
                ptr(face_base + index as i32 + 1)
            } else {
                SatPointer::NULL
            };
            sat.add_face(
                next,
                ptr(loop_base + index as i32),
                ptr(shell),
                ptr(surface),
                Sense::Forward,
                Sidedness::Single,
            );
        }
        sat.add_shell(ptr(face_base), ptr(lump));
        sat.add_lump(ptr(shell), ptr(0));
        if let Some(body) = sat.record_mut(0) {
            body.tokens[1] = SatToken::Pointer(ptr(lump));
        }
        sat.complete_brep_links();
        sat
    }

    /// A single flat 10 x 10 spline-surface face with p-curves. Its loop is
    /// (0,0) -> (10,0) -> (10,10) -> (0,10). The last two edges are stored
    /// the other way round, so their coedges are `Reversed`. With
    /// `pcurves_follow_coedges` their p-curves already run in the coedge's
    /// direction, as in AutoCAD-written lift and rail models; otherwise they
    /// run in the edge's direction.
    fn spline_square(pcurves_follow_coedges: bool) -> SatDocument {
        use crate::entities::acis::{SatPointer, SatToken, Sidedness};
        let ptr = SatPointer::new;
        let mut sat = SatDocument::new_body();
        let surface = sat.add_spline_surface(
            false,
            false,
            1,
            1,
            false,
            false,
            &[(0.0, 2), (10.0, 2)],
            &[(0.0, 2), (10.0, 2)],
            &[
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [10.0, 10.0, 0.0],
            ],
            None,
            1.0e-9,
        );
        let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let vertices: Vec<i32> = corners
            .iter()
            .map(|[x, y]| {
                let point = sat.add_point(*x, *y, 0.0);
                sat.add_vertex(SatPointer::NULL, ptr(point))
            })
            .collect();
        // Edge k runs from `from` to `to`; edges 2 and 3 are stored reversed.
        let spans = [(0, 1, false), (1, 2, false), (3, 2, true), (0, 3, true)];
        let mut edges = Vec::new();
        let mut pcurves = Vec::new();
        for &(from, to, reversed) in &spans {
            let [x0, y0] = corners[from];
            let [x1, y1] = corners[to];
            let length = ((x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0)).sqrt();
            let curve = sat
                .add_straight_curve([x0, y0, 0.0], [(x1 - x0) / length, (y1 - y0) / length, 0.0]);
            edges.push(sat.add_edge(
                ptr(vertices[from]),
                0.0,
                ptr(vertices[to]),
                length,
                SatPointer::NULL,
                ptr(curve),
                Sense::Forward,
            ));
            let (a, b) = if reversed && pcurves_follow_coedges {
                (corners[to], corners[from])
            } else {
                (corners[from], corners[to])
            };
            pcurves.push(sat.add_pcurve(
                false,
                1,
                false,
                &[(0.0, 2), (1.0, 2)],
                &[a, b],
                None,
                1.0e-9,
                surface,
                (0.0, 0.0),
            ));
        }
        let base = sat.records.len() as i32;
        let co = |i: i32| ptr(base + (i + 4) % 4);
        let (loop_index, face, shell, lump) = (base + 4, base + 5, base + 6, base + 7);
        for k in 0..4 {
            let sense = if spans[k as usize].2 {
                Sense::Reversed
            } else {
                Sense::Forward
            };
            let index = sat.add_coedge(
                co(k + 1),
                co(k - 1),
                SatPointer::NULL,
                ptr(edges[k as usize]),
                sense,
                ptr(loop_index),
            );
            let record = sat.record_mut(index as usize).unwrap();
            *record.tokens.last_mut().unwrap() = SatToken::Pointer(ptr(pcurves[k as usize]));
        }
        sat.add_loop(SatPointer::NULL, co(0), ptr(face));
        sat.add_face(
            SatPointer::NULL,
            ptr(loop_index),
            ptr(shell),
            ptr(surface),
            Sense::Forward,
            Sidedness::Single,
        );
        sat.add_shell(ptr(face), ptr(lump));
        sat.add_lump(ptr(shell), ptr(0));
        if let Some(body) = sat.record_mut(0) {
            body.tokens[1] = SatToken::Pointer(ptr(lump));
        }
        sat.complete_brep_links();
        sat
    }

    /// The (angle, height) loop of a quarter-cylinder fillet stored as a
    /// spline face in a real rail model (face 9883 of rail 127163140402).
    /// Most bottom-row heights are 0.19012000000000742, but points 3, 5 and
    /// 13 read 0.19012000000000745: that 3e-17 makes them reflex, earcut
    /// stalls and then deletes every exactly collinear point. Those points
    /// are the neighbours' shared edge samples, so the face left cracks.
    fn rail_fillet_ring() -> Vec<(f64, f64)> {
        let low = 0.19012000000000742;
        let bump = 0.19012000000000745;
        let high = 2.090120000000006;
        let angles = [
            std::f64::consts::FRAC_PI_2,
            1.6689710972195777,
            1.7671458676442586,
            1.8653206380689396,
            1.9634954084936207,
            2.061670178918302,
            2.1598449493429825,
            2.2580197197676637,
            2.356194490192345,
            2.454369260617026,
            2.552544031041707,
            2.650718801466388,
            2.748893571891069,
            2.84706834231575,
            2.945243112740431,
            3.043417883165112,
            PI,
        ];
        let mut ring: Vec<(f64, f64)> = angles
            .iter()
            .enumerate()
            .map(|(index, angle)| {
                (
                    *angle,
                    if matches!(index, 3 | 5 | 13) {
                        bump
                    } else {
                        low
                    },
                )
            })
            .collect();
        ring.extend(angles.iter().rev().map(|angle| (*angle, high)));
        ring[32].0 = 1.668971097219578; // as read, one ulp off its bottom twin
        ring
    }

    /// Spline normals from derivatives can point the wrong way at a few
    /// triangles (collapsed corners, patch borders). Flipping those triangles
    /// one by one broke the winding against their neighbours: a real rail had
    /// 894 same-direction edges before orientation and 17 429 after. A face
    /// keeps one consistent winding, chosen by its normals as a whole, and a
    /// normal that opposes its triangle is replaced by the triangle's own.
    #[test]
    fn orientation_keeps_a_face_consistent_when_some_normals_are_wrong() {
        let up = Vector3::UNIT_Z;
        let centre = Vector3::new(0.0, 0.0, 0.0);
        let rim = [
            Vector3::new(2.0, 0.0, 0.0),
            Vector3::new(0.0, 2.0, 0.0),
            Vector3::new(-2.0, 0.0, 0.0),
            Vector3::new(0.0, -2.0, 0.0),
        ];
        let mut tess = Tessellation::new();
        for k in 0..3 {
            // Counter-clockwise from +Z; the last triangle's normals are wrong.
            tess.triangles.extend([centre, rim[k], rim[k + 1]]);
            let normal = if k == 2 { -up } else { up };
            tess.normals.extend([normal; 3]);
        }
        orient_triangles(&mut tess);
        for (index, triangle) in tess.triangles.as_chunks::<3>().0.iter().enumerate() {
            let geometric = (triangle[1] - triangle[0]).cross(&(triangle[2] - triangle[0]));
            assert!(geometric.z > 0.0, "triangle {index} was flipped");
        }
        for normal in &tess.normals {
            assert!(normal.z > 0.99, "normal not repaired: {normal:?}");
        }
    }

    /// The inserted midpoints are numbered the same way on every run.
    #[test]
    fn trimmed_parameter_triangulation_is_the_same_every_time() {
        let ring = vec![(0.0, 0.0), (1.5, 0.0), (3.0, 0.0), (3.0, 4.0), (1.5, 4.0), (0.0, 4.0)];
        let point_at = |a: f64, h: f64| Vector3::new(5.0 * a.cos(), 5.0 * a.sin(), h);
        let triangulate = || triangulate_parameters(std::slice::from_ref(&ring), point_at, 0.01, None).unwrap();
        let first = triangulate();
        assert!(first.0.len() > ring.len() + 4, "no midpoints inserted");
        for run in 1..8 {
            assert!(triangulate() == first, "run {run} differs from the first");
        }
    }

    /// Every boundary point of a trimmed face must be a triangle vertex, and
    /// the triangles must tile the loop exactly in parameter space.
    #[test]
    fn trimmed_parameter_triangulation_keeps_collinear_boundary_points() {
        let ring = rail_fillet_ring();
        let point_at = |a: f64, h: f64| Vector3::new(0.5 * a.cos(), 0.5 * a.sin(), h);
        let sources: Vec<Vector3> = ring.iter().map(|&(a, h)| point_at(a, h)).collect();
        let (parameters, indices, _) =
            triangulate_parameters(std::slice::from_ref(&ring), point_at, 0.1, Some(&[sources])).unwrap();
        let count = ring.len();
        let used: std::collections::HashSet<usize> = indices.iter().flatten().copied().collect();
        let unused: Vec<usize> = (0..count).filter(|index| !used.contains(index)).collect();
        assert!(unused.is_empty(), "boundary points never used: {unused:?}");
        let area = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
            ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)) * 0.5
        };
        let ring_area = (0..count)
            .map(|index| {
                let (a, b) = (ring[index], ring[(index + 1) % count]);
                (a.0 * b.1 - b.0 * a.1) * 0.5
            })
            .sum::<f64>()
            .abs();
        let covered: f64 = indices
            .iter()
            .map(|t| area(parameters[t[0]], parameters[t[1]], parameters[t[2]]).abs())
            .sum();
        assert!(
            (covered - ring_area).abs() < 1e-9 * ring_area.max(1.0),
            "triangles cover {covered}, ring {ring_area}"
        );
    }

    /// Spline faces of real lift and rail models lost most of their
    /// triangles: their reversed coedges carry p-curves that already run in
    /// the coedge's direction, and reversing them again made the parameter
    /// loop zigzag, so earcut found only a few triangles. The p-curve order
    /// must follow the loop whichever way the p-curve is stored.
    #[test]
    fn spline_face_loop_is_continuous_for_either_pcurve_direction() {
        for follow in [false, true] {
            let sat = spline_square(follow);
            let tess = tessellate_with_tolerance(&sat, Some(0.1));
            let area = total_area(&tess);
            assert!(
                (area - 100.0).abs() < 1e-6,
                "p-curves follow coedges: {follow}: area {area}, {} triangles",
                tess.triangles.len() / 3
            );
        }
    }

    /// A seamed cylinder side used to go through the trimmed-surface path,
    /// whose refinement ignores the requested tolerance (it is capped at
    /// 0.1 % of the radius) and split long seam-to-seam slivers up to sixteen
    /// times: about 25 000 triangles for a 50 x 100 cylinder at any tolerance.
    /// It is a ruled band between two parallels, like the two-ring cylinder.
    #[test]
    fn seamed_cylinder_side_is_ruled_like_a_two_ring_cylinder() {
        let (radius, height) = (50.0, 100.0);
        for tolerance in [0.5, 0.1] {
            let seamed =
                tessellate_with_tolerance(&seamed_cylinder(radius, height), Some(tolerance));
            let rings = tessellate_with_tolerance(
                &crate::entities::acis::primitives::build_cylinder([0.0; 3], radius, height),
                Some(tolerance),
            );
            let seamed_count = seamed.triangles.len() / 3;
            let rings_count = rings.triangles.len() / 3;
            assert!(rings_count > 0);
            assert!(
                seamed_count <= rings_count + rings_count / 10 + 4,
                "tolerance {tolerance}: seamed {seamed_count} triangles, two rings {rings_count}"
            );
            // Closed surface area: side plus two caps, within the chord error.
            let expected = TAU * radius * height + 2.0 * PI * radius * radius;
            let area = total_area(&seamed);
            assert!(
                (area - expected).abs() < expected * 0.01,
                "area {area} vs {expected}"
            );
            // Every side vertex lies on the cylinder.
            for point in &seamed.triangles {
                if point.z > 1e-9 && point.z < height - 1e-9 {
                    let r = (point.x * point.x + point.y * point.y).sqrt();
                    assert!((r - radius).abs() < 1e-6, "off the surface: {point:?}");
                }
            }
        }
    }

    /// Real SAB solids store some spline edges with `t = [0, 0]` although the
    /// two vertices are millimetres apart. The faceter used to give such an
    /// edge no points and then index into it.
    #[test]
    fn spline_edge_without_a_parameter_range_is_found_from_its_vertices() {
        let (sat, start, end) = cube_with_replaced_edge(
            |sat, start, end| segment_spline(sat, start, end, Vector3::ZERO),
            0.0,
            0.0,
        );
        let tess = tessellate(&sat);
        assert!(!tess.triangles.is_empty());
        assert!(
            (total_area(&tess) - 600.0).abs() < 1e-6,
            "area {}",
            total_area(&tess)
        );
        // The edge still runs between its two vertices.
        let reaches = |target: Vector3| {
            tess.triangles
                .iter()
                .any(|point| (*point - target).length() < 1e-9)
        };
        assert!(reaches(start) && reaches(end));
    }

    /// When the vertices are not on the spline, the edge is the straight chord
    /// between them, which keeps the faces closed.
    #[test]
    fn spline_edge_off_its_vertices_falls_back_to_the_chord() {
        let (sat, _, _) = cube_with_replaced_edge(
            |sat, start, end| segment_spline(sat, start, end, Vector3::new(0.0, 0.0, 5.0)),
            0.0,
            0.0,
        );
        let tess = tessellate(&sat);
        assert!(
            (total_area(&tess) - 600.0).abs() < 1e-6,
            "area {}",
            total_area(&tess)
        );
    }

    /// An ellipse edge with no sweep between distinct vertices cannot be
    /// sampled either. It also falls back to the chord.
    #[test]
    fn ellipse_edge_without_a_sweep_falls_back_to_the_chord() {
        let (sat, _, _) = cube_with_replaced_edge(
            |sat, start, end| {
                let center = (start + end) * 0.5;
                let major = (end - start) * 0.5;
                sat.add_ellipse_curve(
                    [center.x, center.y, center.z],
                    [0.0, 0.0, 1.0],
                    [major.x, major.y, major.z],
                    1.0,
                )
            },
            1.0,
            1.0,
        );
        let tess = tessellate(&sat);
        assert!(
            (total_area(&tess) - 600.0).abs() < 1e-6,
            "area {}",
            total_area(&tess)
        );
    }

    #[test]
    fn spline_parameter_of_a_point_on_the_curve() {
        let control = [
            [0.0, 0.0, 0.0, 1.0],
            [5.0, 10.0, 0.0, 1.0],
            [10.0, 0.0, 0.0, 1.0],
        ];
        let knots = [0.0, 0.0, 0.0, 2.0, 2.0, 2.0];
        for parameter in [0.0, 0.3, 1.0, 1.7, 2.0] {
            let point = de_boor(2, &knots, &control, parameter);
            let (found, distance) =
                spline_parameter_of(2, &knots, &control, point).expect("projection");
            assert!(distance < 1e-9, "distance {distance} at {parameter}");
            assert!((found - parameter).abs() < 1e-6, "{found} vs {parameter}");
        }
    }

    #[test]
    fn trimmed_spline_hole_wall_has_no_chord_fans() {
        let r = 2.25;
        let h = 1.2;
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let arc = [
            (r, 0.0, 1.0),
            (r, r, s),
            (0.0, r, 1.0),
            (-r, r, s),
            (-r, 0.0, 1.0),
        ];
        let mut control_points = Vec::with_capacity(10);
        for &z in &[0.0, h] {
            for &(x, y, w) in &arc {
                control_points.push([x * w, y * w, z * w, w]);
            }
        }
        let patch = SatBSplineSurface {
            rational: true,
            degree_u: 2,
            degree_v: 1,
            u_closure: None,
            v_closure: None,
            u_singularity: None,
            v_singularity: None,
            u_knots: vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
            v_knots: vec![0.0, 0.0, 1.0, 1.0],
            control_count_u: 5,
            control_count_v: 2,
            control_points,
            fit_tolerance: None,
        };
        let n = 16usize;
        let mut ring_uv = Vec::with_capacity(2 * (n + 1));
        for i in 0..=n {
            ring_uv.push((i as f64 / n as f64, 0.0));
        }
        for i in (0..=n).rev() {
            ring_uv.push((i as f64 / n as f64, 1.0));
        }
        let boundary: Vec<Vector3> = ring_uv
            .iter()
            .map(|&(u, v)| eval_spline(&patch, u, v))
            .collect();
        let place = Placement {
            linear: Matrix3::identity(),
            normal_map: Matrix3::identity(),
            translation: Vector3::ZERO,
            explicit_tolerance: false,
        };
        let mut tess = Tessellation::new();
        facet_trimmed_spline(
            &patch,
            &[ring_uv],
            std::slice::from_ref(&boundary),
            Sense::Forward,
            &place,
            1.0,
            &mut tess,
        );
        assert!(!tess.triangles.is_empty());
        for point in &boundary {
            assert!(
                tess.triangles.iter().any(|p| (*p - *point).length() < 1e-9),
                "boundary sample dropped: {point:?}"
            );
        }
        for tri in tess.triangles.as_chunks::<3>().0 {
            let angles: Vec<f64> = tri.iter().map(|p| p.y.atan2(p.x)).collect();
            let mut max_dtheta = 0.0_f64;
            for k in 0..3 {
                let mut d = (angles[(k + 1) % 3] - angles[k]).abs();
                if d > PI {
                    d = TAU - d;
                }
                max_dtheta = max_dtheta.max(d);
            }
            assert!(
                max_dtheta <= 20.0_f64.to_radians(),
                "chord fan across hole wall: max_dtheta={:.1} deg, tri={tri:?}",
                max_dtheta.to_degrees()
            );
            let centroid = (tri[0] + tri[1] + tri[2]) / 3.0;
            let cr = centroid.x.hypot(centroid.y);
            assert!(
                (cr - r).abs() <= 0.05,
                "triangle centroid flattened off cylinder: r={cr:.3} vs {r}"
            );
        }
    }

    #[test]
    fn push_ruled_open_arc_crossing_pi_does_not_fan() {
        let frame = ConeFrame {
            center: Vector3::ZERO,
            axis: Vector3::UNIT_Z,
            major: Vector3::UNIT_X * 2.25,
            minor: Vector3::UNIT_Y * 2.25,
            sin_half: 0.0,
            cos_half: 1.0,
            radius: 2.25,
        };
        let n = 16usize;
        // Open ~86 deg arc crossing +/- pi: first runs forward 3.0..4.5, second runs backward 4.5..3.0
        // (same arc, as in a seamed/reversed loop: angled_ring yields [3.0..4.5] vs [-3.28..-1.78]).
        let first: Vec<Vector3> = (0..=n)
            .map(|i| frame.point_at(3.0 + 1.5 * i as f64 / n as f64, 0.0))
            .collect();
        let second: Vec<Vector3> = (0..=n)
            .rev()
            .map(|i| frame.point_at(3.0 + 1.5 * i as f64 / n as f64, 1.2))
            .collect();
        let mut tess = Tessellation::new();
        push_ruled(&first, &second, &frame, false, &mut tess);
        assert!(!tess.triangles.is_empty());
        for tri in tess.triangles.as_chunks::<3>().0 {
            let a0 = frame.angle(tri[0]);
            let angles: Vec<f64> = tri
                .iter()
                .map(|p| unwrap_angle(frame.angle(*p), a0))
                .collect();
            let span = angles.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - angles.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                span <= 20.0_f64.to_radians(),
                "open arc push_ruled fanned across pi: span={:.1} deg",
                span.to_degrees()
            );
        }
    }

    #[test]
    fn triangulate_cone_loop_elongated_has_no_chord_fans() {
        let frame = ConeFrame {
            center: Vector3::ZERO,
            axis: Vector3::UNIT_Z,
            major: Vector3::UNIT_X * 2.25,
            minor: Vector3::UNIT_Y * 2.25,
            sin_half: 0.0,
            cos_half: 1.0,
            radius: 2.25,
        };
        let n = 16usize;
        let mut boundary = (0..=n)
            .map(|i| frame.point_at(PI * i as f64 / n as f64, 0.0))
            .collect::<Vec<_>>();
        boundary.push(frame.point_at(PI, 0.6));
        boundary.extend(
            (0..=n)
                .rev()
                .map(|i| frame.point_at(PI * i as f64 / n as f64, 1.2)),
        );
        boundary.push(frame.point_at(0.0, 0.6));

        let (triangles, _) = triangulate_cone_loop(&boundary, &frame, false, 0.1).unwrap();
        assert!(!triangles.is_empty());
        for tri in triangles.as_chunks::<3>().0 {
            let a0 = frame.angle(tri[0]);
            let angles: Vec<f64> = tri
                .iter()
                .map(|p| unwrap_angle(frame.angle(*p), a0))
                .collect();
            let span = angles.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - angles.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                span <= 25.0_f64.to_radians(),
                "cone loop chord fan: span={:.1} deg",
                span.to_degrees()
            );
        }
    }

    #[test]
    fn triangulate_parameters_delaunay_removes_sliver_fans() {
        // Test directly with rail_fillet_ring on a R=2.25 quarter cylinder
        let ring = rail_fillet_ring();
        let point_at = |a: f64, h: f64| Vector3::new(2.25 * a.cos(), 2.25 * a.sin(), h);
        let sources: Vec<Vector3> = ring.iter().map(|&(a, h)| point_at(a, h)).collect();
        let (parameters, indices, _) =
            triangulate_in_lengths(&[ring], &point_at, 1.0, &[sources]).unwrap();
        assert!(!indices.is_empty());
        for tri in &indices {
            let angles: Vec<f64> = tri.iter().map(|&idx| parameters[idx].0).collect();
            let span = angles.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - angles.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                span <= 20.0_f64.to_radians(),
                "sliver fan remains after delaunay/turn refinement: span={:.1} deg",
                span.to_degrees()
            );
        }
    }
}

/// Face audit over a folder of drawings. Not a regular test: run with
/// `ACADRUST_TESS_AUDIT=<folder>` and `--ignored`; writes one line per
/// suspicious face to `<folder>/../tess-audit.tsv`.
#[cfg(test)]
mod audit {
    use super::*;
    use crate::entities::EntityType;

    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".dwg")
            {
                out.push(path);
            }
        }
    }

    #[test]
    #[ignore]
    fn audit_folder() {
        let Ok(root) = std::env::var("ACADRUST_TESS_AUDIT") else {
            return;
        };
        let root = std::path::PathBuf::from(root);
        let mut files = Vec::new();
        walk(&root, &mut files);
        files.sort();
        let mut lines =
            vec!["file\thandle\tface\tsurface\tdeclared\tresolved\ttriangles\tissue".to_string()];
        let mut totals = std::collections::BTreeMap::<String, usize>::new();
        for file in &files {
            let Ok(mut reader) = crate::io::dwg::DwgReader::from_file(file) else {
                continue;
            };
            let Ok(document) = reader.read() else {
                continue;
            };
            for entity in document.entities() {
                let data = match entity {
                    EntityType::Solid3D(e) => &e.acis_data,
                    EntityType::Region(e) => &e.acis_data,
                    EntityType::Body(e) => &e.acis_data,
                    EntityType::Surface(e) => &e.acis_data,
                    _ => continue,
                };
                let Some(sat) = data.parse() else { continue };
                let tess = tessellate_with_tolerance(&sat, Some(0.05));
                // Winding versus stored normals, and the shell's signed volume.
                let mut volume = 0.0;
                let mut against = 0usize;
                for (corners, normals) in tess
                    .triangles
                    .as_chunks::<3>().0.iter()
                    .zip(tess.normals.as_chunks::<3>().0.iter())
                {
                    let (a, b, c) = (corners[0], corners[1], corners[2]);
                    volume += a.dot(&b.cross(&c)) / 6.0;
                    let face = (b - a).cross(&(c - a));
                    if face.dot(&(normals[0] + normals[1] + normals[2])) < 0.0 {
                        against += 1;
                    }
                }
                let count = tess.triangles.len() / 3;
                let (inward, outward) = facing_votes(&tess.triangles);
                let inside_out = inward >= 3 && inward > outward * 2;
                if count > 0 && (inside_out || against * 20 > count) {
                    let issue = if inside_out {
                        "inside-out"
                    } else {
                        "winding-vs-normal"
                    };
                    *totals.entry(format!("{issue}\tsolid")).or_default() += 1;
                    let key = |p: Vector3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
                    let mut uses = HashMap::<([u64; 3], [u64; 3]), u32>::new();
                    for t in tess.triangles.as_chunks::<3>().0 {
                        for side in 0..3 {
                            let (a, b) = (key(t[side]), key(t[(side + 1) % 3]));
                            *uses.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
                        }
                    }
                    let open = uses.values().filter(|&&n| n == 1).count() as f64
                        / uses.len().max(1) as f64;
                    let faces = tess.face_ranges.len();
                    lines.push(format!(
                        "{}\t{:X}\t-\tsolid faces={faces} open={open:.3}\t{count}\t{against}\t{volume:.3}\t{issue}",
                        file.strip_prefix(&root).unwrap_or(file).display(),
                        entity.common().handle.value(),
                    ));
                }
                for (index, (kind, declared, resolved, triangles)) in
                    tess.face_audit.iter().enumerate()
                {
                    let curved_full = (kind.contains("sphere") || kind.contains("torus"))
                        && *declared > 0
                        && *resolved == 0
                        && *triangles > 0;
                    let issue = if *triangles == 0 {
                        "no-triangles"
                    } else if curved_full {
                        "trimmed-face-drawn-whole"
                    } else if *resolved < *declared {
                        "loop-dropped"
                    } else {
                        continue;
                    };
                    *totals.entry(format!("{issue}\t{kind}")).or_default() += 1;
                    lines.push(format!(
                        "{}\t{:X}\t{index}\t{kind}\t{declared}\t{resolved}\t{triangles}\t{issue}",
                        file.strip_prefix(&root).unwrap_or(file).display(),
                        entity.common().handle.value(),
                    ));
                }
            }
        }
        lines.push(String::new());
        for (key, count) in &totals {
            lines.push(format!("TOTAL\t{key}\t{count}"));
        }
        let target = std::path::PathBuf::from(std::env::var("ACADRUST_TESS_AUDIT_OUT").unwrap());
        std::fs::write(&target, lines.join("\n")).unwrap();
        eprintln!("{} files, report {}", files.len(), target.display());
    }
}

#[cfg(test)]
mod trimmed_cone_band_tests {
    use super::*;
    use crate::entities::acis::primitives;

    fn ring(frame: &ConeFrame, height: f64, count: usize) -> Vec<Vector3> {
        (0..count)
            .map(|index| {
                frame.point_at(TAU * index as f64 / count as f64, height)
            })
            .collect()
    }

    fn triangle_area_sum(triangles: &[Vector3]) -> f64 {
        triangles
            .as_chunks::<3>().0.iter()
            .map(|triangle| {
                0.5 * (triangle[1] - triangle[0])
                    .cross(&(triangle[2] - triangle[0]))
                    .length()
            })
            .sum()
    }

    /// A periodic cone band with two winding end rings and a closed trim hole in
    /// between is the tessellated shape of a tee run face. Ruling only the first
    /// two loops drops the hole and covers the full band instead.
    #[test]
    fn trimmed_cone_band_leaves_its_trim_hole_open() {
        let sat = primitives::build_cylinder([0.0, 0.0, 0.0], 5.0, 20.0);
        let place = Placement::from_document(&sat);
        let mut cone = None;
        for face in sat.faces() {
            let Some(surface) = sat.resolve(face.surface()) else {
                continue;
            };
            if let Some(found) = SatConeSurface::from_record(surface) {
                cone = Some(found);
                break;
            }
        }
        let cone = cone.expect("cylinder has a cone surface");
        let frame = ConeFrame::from_surface(&cone, &place);
        let low = ring(&frame, 0.0, 48);
        let high = ring(&frame, 20.0, 48);
        // Closed trim hole on the side: an ellipse in (angle, height) space that
        // stays strictly between the two ends and never wraps around the axis.
        let hole = (0..48)
            .map(|index| {
                let phase = TAU * index as f64 / 48.0;
                frame.point_at(phase.cos(), 10.0 + 4.0 * phase.sin())
            })
            .collect::<Vec<_>>();
        let mut tess = Tessellation::new();
        facet_cone(
            &cone,
            &[low, high, hole],
            Sense::Forward,
            &place,
            0.05,
            &mut tess,
        );
        let full_band = TAU * 5.0 * 20.0;
        let area = triangle_area_sum(&tess.triangles);
        assert!(
            area < full_band * 0.97,
            "the trim hole was ignored: triangulated {area:.1} mm2 of the full band {full_band:.1} mm2"
        );
        assert!(
            area > full_band * 0.70,
            "the trimmed band lost surface: triangulated {area:.1} mm2 of the full band {full_band:.1} mm2"
        );
    }
}