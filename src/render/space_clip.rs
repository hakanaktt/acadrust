//! Cutting primitives at a plane, and the perspective picture of a viewport.
//!
//! Both work on the primitives a walk pushed since a mark of the four lists
//! of a [`Scene`], in the coordinates they were emitted in.

use crate::types::{Matrix3, Matrix4, Transform, Vector3};

use super::curves::{needs_curve_bounds, sample_curve};
use super::scene::{Fill, Picture, Scene, Stroke, StrokePattern};

/// Lengths of the four primitive lists of a scene: what follows was drawn
/// after the mark was taken.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Marks {
    pub strokes: usize,
    pub fills: usize,
    pub glyphs: usize,
    pub pictures: usize,
}

/// The half space `normal · p + offset >= 0`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HalfSpace {
    pub normal: Vector3,
    pub offset: f64,
}

impl HalfSpace {
    fn side(&self, point: Vector3) -> f64 {
        self.normal.dot(&point) + self.offset
    }

    /// Whether `point` is kept, with a tolerance relative to the size of the
    /// plane equation so that what lies on the plane stays.
    fn holds(&self, point: Vector3) -> bool {
        self.side(point) >= -1e-9 * (1.0 + self.offset.abs())
    }
}

/// The inverse of an affine matrix, `None` when it is singular.
pub(crate) fn affine_inverse(matrix: &Matrix4) -> Option<Matrix4> {
    let m = &matrix.m;
    let linear = Matrix3::from_rows(
        [m[0][0], m[0][1], m[0][2]],
        [m[1][0], m[1][1], m[1][2]],
        [m[2][0], m[2][1], m[2][2]],
    );
    let inverse = linear.inverse()?;
    let moved = inverse * Vector3::new(m[0][3], m[1][3], m[2][3]);
    let mut out = Matrix4::from_matrix3(inverse);
    out.m[0][3] = -moved.x;
    out.m[1][3] = -moved.y;
    out.m[2][3] = -moved.z;
    Some(out)
}

/// The half space of the points whose image under `to_local` has
/// `sign * z >= sign * level`: a plane of constant local z, seen from the
/// coordinates the primitives are in.
pub(crate) fn local_z_half_space(to_local: &Matrix4, level: f64, sign: f64) -> HalfSpace {
    let row = to_local.m[2];
    HalfSpace {
        normal: Vector3::new(row[0], row[1], row[2]) * sign,
        offset: (row[3] - level) * sign,
    }
}

/// The straight chords of a stroke, fine enough to cut or project: the
/// curves of an analytic stroke are sampled, a closed stroke is closed.
fn chords(stroke: &Stroke) -> Vec<Vector3> {
    let mut points: Vec<Vector3> = if stroke.curves.is_empty() {
        stroke.points.clone()
    } else {
        let mut points: Vec<Vector3> = Vec::new();
        for curve in &stroke.curves {
            let samples = sample_curve(curve, 32);
            let skip = usize::from(points.last() == samples.first());
            points.extend(samples.into_iter().skip(skip));
        }
        points
    };
    if stroke.closed && points.len() > 2 && points.first() != points.last() {
        points.push(points[0]);
    }
    points
}

/// The points a stroke reaches: its chords, or samples of its curves when
/// the points are only their ends.
fn reach(stroke: &Stroke) -> Vec<Vector3> {
    if needs_curve_bounds(stroke) {
        chords(stroke)
    } else {
        stroke.points.clone()
    }
}

/// Where the segment from `inside` to `outside` meets the plane.
fn crossing(plane: &HalfSpace, from: Vector3, to: Vector3) -> f64 {
    let (a, b) = (plane.side(from), plane.side(to));
    let span = a - b;
    if span.abs() <= f64::MIN_POSITIVE {
        0.0
    } else {
        (a / span).clamp(0.0, 1.0)
    }
}

/// Cuts what was drawn since `from` at the plane of `plane` and keeps the
/// part inside the half space: strokes are cut where they cross the plane
/// (a cut analytic stroke becomes its chords), fills and pictures triangle by
/// triangle. A text run is kept or dropped by its anchor. A stroke kept
/// whole with its linetype pattern keeps the pattern in each piece, the
/// phase moved by the arc length cut off before it.
pub(crate) fn clip_half_space(
    scene: &mut Scene,
    patterns: &[Vec<f64>],
    from: Marks,
    plane: &HalfSpace,
) {
    let strokes = scene
        .strokes
        .split_off(from.strokes.min(scene.strokes.len()));
    for stroke in strokes {
        let reached = reach(&stroke);
        let inside = reached.iter().filter(|point| plane.holds(**point)).count();
        if inside == reached.len() {
            scene.strokes.push(stroke);
            continue;
        }
        if inside == 0 || stroke.dot {
            continue;
        }
        cut_stroke(scene, patterns, &stroke, plane);
    }
    let fills = scene.fills.split_off(from.fills.min(scene.fills.len()));
    for fill in fills {
        if fill.triangles.iter().all(|point| plane.holds(*point)) {
            scene.fills.push(fill);
        } else if let Some(cut) = cut_fill(&fill, plane) {
            scene.fills.push(cut);
        }
    }
    let pictures = scene
        .pictures
        .split_off(from.pictures.min(scene.pictures.len()));
    for picture in pictures {
        if picture.triangles.iter().all(|point| plane.holds(*point)) {
            scene.pictures.push(picture);
        } else if let Some(cut) = cut_picture(&picture, plane) {
            scene.pictures.push(cut);
        }
    }
    let glyphs = scene.glyphs.split_off(from.glyphs.min(scene.glyphs.len()));
    scene
        .glyphs
        .extend(glyphs.into_iter().filter(|glyph| plane.holds(glyph.anchor)));
}

/// The runs of `stroke` inside `plane`, pushed as open strokes of chords.
fn cut_stroke(scene: &mut Scene, patterns: &[Vec<f64>], stroke: &Stroke, plane: &HalfSpace) {
    let points = chords(stroke);
    let period = stroke.pattern.as_deref().map(|pattern| {
        let length: f64 = patterns
            .get(pattern.pattern as usize)
            .map_or(0.0, |elements| elements.iter().map(|e| e.abs()).sum());
        length * pattern.stretch
    });
    let mut push = |run: Vec<Vector3>, start: f64| {
        if run.len() < 2 {
            return;
        }
        let pattern = stroke.pattern.as_deref().map(|pattern| {
            let phase = pattern.phase + start;
            let phase = match period {
                Some(period) if period > 0.0 && period.is_finite() => phase.rem_euclid(period),
                _ => phase,
            };
            Box::new(StrokePattern { phase, ..*pattern })
        });
        scene.strokes.push(Stroke {
            points: run,
            closed: false,
            dot: false,
            style: std::sync::Arc::clone(&stroke.style),
            source: stroke.source.clone(),
            path: stroke.path,
            curves: Vec::new(),
            pattern,
            order: stroke.order,
        });
    };
    let mut run: Vec<Vector3> = Vec::new();
    let mut run_start = 0.0;
    let mut travelled = 0.0;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = (b - a).length();
        match (plane.holds(a), plane.holds(b)) {
            (true, true) => {
                if run.is_empty() {
                    run_start = travelled;
                    run.push(a);
                }
                run.push(b);
            }
            (true, false) => {
                if run.is_empty() {
                    run_start = travelled;
                    run.push(a);
                }
                run.push(a + (b - a) * crossing(plane, a, b));
                push(std::mem::take(&mut run), run_start);
            }
            (false, true) => {
                let t = crossing(plane, a, b);
                run_start = travelled + length * t;
                run = vec![a + (b - a) * t, b];
            }
            (false, false) => {}
        }
        travelled += length;
    }
    push(run, run_start);
}

/// One corner of a triangle being cut, with what is interpolated along it.
#[derive(Clone, Copy)]
struct Corner {
    point: Vector3,
    rgb: [f64; 3],
    normal: Vector3,
    uv: [f32; 2],
}

fn blend(a: &Corner, b: &Corner, t: f64) -> Corner {
    let mix = |x: f64, y: f64| x + (y - x) * t;
    Corner {
        point: a.point + (b.point - a.point) * t,
        rgb: [
            mix(a.rgb[0], b.rgb[0]),
            mix(a.rgb[1], b.rgb[1]),
            mix(a.rgb[2], b.rgb[2]),
        ],
        normal: a.normal + (b.normal - a.normal) * t,
        uv: [
            a.uv[0] + (b.uv[0] - a.uv[0]) * t as f32,
            a.uv[1] + (b.uv[1] - a.uv[1]) * t as f32,
        ],
    }
}

/// The triangles of the part of `triangle` inside `plane`.
fn cut_triangle(triangle: [Corner; 3], plane: &HalfSpace) -> Vec<[Corner; 3]> {
    let mut kept: Vec<Corner> = Vec::with_capacity(4);
    for index in 0..3 {
        let (a, b) = (triangle[index], triangle[(index + 1) % 3]);
        let (a_in, b_in) = (plane.holds(a.point), plane.holds(b.point));
        if a_in {
            kept.push(a);
        }
        if a_in != b_in {
            kept.push(blend(&a, &b, crossing(plane, a.point, b.point)));
        }
    }
    (1..kept.len().saturating_sub(1))
        .map(|index| [kept[0], kept[index], kept[index + 1]])
        .collect()
}

fn cut_fill(fill: &Fill, plane: &HalfSpace) -> Option<Fill> {
    let shaded = fill.vertex_rgb.len() == fill.triangles.len();
    let lit = fill.normals.len() == fill.triangles.len();
    let mut triangles = Vec::new();
    let mut colours = Vec::new();
    let mut normals = Vec::new();
    for (number, corners) in fill.triangles.as_chunks::<3>().0.iter().enumerate() {
        let corner = |index: usize| {
            let at = number * 3 + index;
            Corner {
                point: corners[index],
                rgb: if shaded {
                    fill.vertex_rgb[at].map(f64::from)
                } else {
                    [0.0; 3]
                },
                normal: if lit { fill.normals[at] } else { Vector3::ZERO },
                uv: [0.0; 2],
            }
        };
        for part in cut_triangle([corner(0), corner(1), corner(2)], plane) {
            for corner in part {
                triangles.push(corner.point);
                if shaded {
                    colours.push(
                        corner
                            .rgb
                            .map(|channel| channel.round().clamp(0.0, 255.0) as u8),
                    );
                }
                if lit {
                    let length = corner.normal.length();
                    normals.push(if length > 1e-12 {
                        corner.normal * (1.0 / length)
                    } else {
                        Vector3::ZERO
                    });
                }
            }
        }
    }
    if triangles.is_empty() {
        return None;
    }
    Some(Fill {
        triangles,
        vertex_rgb: colours,
        normals,
        // A cut face is no longer the whole analytic surface.
        analytic: None,
        ..fill.clone()
    })
}

fn cut_picture(picture: &Picture, plane: &HalfSpace) -> Option<Picture> {
    let mut triangles = Vec::new();
    let mut uvs = Vec::new();
    for (corners, uv) in picture
        .triangles
        .as_chunks::<3>()
        .0
        .iter()
        .zip(picture.uvs.as_chunks::<3>().0)
    {
        let corner = |index: usize| Corner {
            point: corners[index],
            rgb: [0.0; 3],
            normal: Vector3::ZERO,
            uv: uv[index],
        };
        for part in cut_triangle([corner(0), corner(1), corner(2)], plane) {
            for corner in part {
                triangles.push(corner.point);
                uvs.push(corner.uv);
            }
        }
    }
    if triangles.is_empty() {
        return None;
    }
    Some(Picture {
        triangles,
        uvs,
        ..picture.clone()
    })
}

/// The camera of a perspective viewport, in the coordinates the model
/// picture was emitted in by the viewport's parallel projection.
///
/// AutoCAD's perspective views put the camera at the target plus the view
/// direction, whose length is the camera distance. What lies in the plane
/// through the target is drawn as the parallel projection draws it, and a
/// point `depth` nearer to the camera than that plane is drawn
/// `distance / (distance - depth)` times as far from the view axis.
#[derive(Debug, Clone)]
pub(crate) struct Camera {
    /// Where the view axis meets the plane through the target.
    pub axis_point: Vector3,
    /// Unit vector along the view axis toward the camera.
    pub axis: Vector3,
    /// Distance of a point toward the camera from the target plane, in
    /// model units: `depth.normal · p + depth.offset`.
    pub depth: HalfSpace,
    /// Camera distance from the target, in model units.
    pub distance: f64,
    /// Size of the picture of the target plane against the one the parallel
    /// projection draws: the lens decides it, not the stored view height.
    pub magnification: f64,
}

impl Camera {
    /// The camera of a view along `direction` (toward the camera, its length
    /// the camera distance) at `target`, whose parallel picture `to_paper`
    /// emitted. `None` when the view has no camera distance.
    pub(crate) fn new(
        to_paper: &Transform,
        target: Vector3,
        direction: Vector3,
        magnification: f64,
    ) -> Option<Self> {
        let distance = direction.length();
        if !(distance.is_finite() && distance > 1e-9) {
            return None;
        }
        let unit = direction * (1.0 / distance);
        let to_model = affine_inverse(&to_paper.matrix)?;
        // depth(p) = unit · (to_model(p) - target)
        let row = |index: usize| {
            Vector3::new(
                to_model.m[0][index],
                to_model.m[1][index],
                to_model.m[2][index],
            )
        };
        let normal = Vector3::new(unit.dot(&row(0)), unit.dot(&row(1)), unit.dot(&row(2)));
        let offset = unit.dot(&row(3)) - unit.dot(&target);
        let axis = to_paper.apply_rotation(unit);
        let length = axis.length();
        if !(length.is_finite() && length > 1e-12) {
            return None;
        }
        Some(Self {
            axis_point: to_paper.apply(target),
            axis: axis * (1.0 / length),
            depth: HalfSpace { normal, offset },
            distance,
            magnification: if magnification.is_finite() && magnification > 0.0 {
                magnification
            } else {
                1.0
            },
        })
    }

    /// The half space in front of the camera: what is nearer than a
    /// thousandth of the camera distance, or behind it, has no picture.
    pub(crate) fn visible(&self) -> HalfSpace {
        HalfSpace {
            normal: self.depth.normal * -1.0,
            offset: self.distance * 0.999 - self.depth.offset,
        }
    }

    /// The perspective picture of a point of the parallel picture. The
    /// component along the view axis is kept, so depth still sorts.
    pub(crate) fn project(&self, point: Vector3) -> Vector3 {
        let depth = self.depth.side(point);
        let factor = self.magnification * self.distance / (self.distance - depth).max(1e-12);
        let offset = point - self.axis_point;
        let along = self.axis * offset.dot(&self.axis);
        self.axis_point + (offset - along) * factor + along
    }
}

/// Replaces the parallel picture drawn since `from` by its perspective
/// picture: what is behind the camera is cut off, then every point is
/// projected. Curves become chords (a projected arc is no arc); a straight
/// segment stays straight. A text run is moved and sized as a whole by the
/// picture of its anchor, which is exact only for text that faces the camera.
/// A linetype pattern kept on a stroke keeps its lengths.
pub(crate) fn project_perspective(
    scene: &mut Scene,
    patterns: &[Vec<f64>],
    from: Marks,
    camera: &Camera,
) {
    clip_half_space(scene, patterns, from, &camera.visible());
    let start = from.strokes.min(scene.strokes.len());
    for stroke in &mut scene.strokes[start..] {
        if !stroke.curves.is_empty() {
            stroke.points = chords(stroke);
            stroke.curves = Vec::new();
            stroke.closed = false;
        }
        for point in &mut stroke.points {
            *point = camera.project(*point);
        }
    }
    let start = from.fills.min(scene.fills.len());
    for fill in &mut scene.fills[start..] {
        fill.analytic = None;
        for point in &mut fill.triangles {
            *point = camera.project(*point);
        }
    }
    let start = from.pictures.min(scene.pictures.len());
    for picture in &mut scene.pictures[start..] {
        for point in &mut picture.triangles {
            *point = camera.project(*point);
        }
    }
    let start = from.glyphs.min(scene.glyphs.len());
    for glyph in &mut scene.glyphs[start..] {
        let anchor = camera.project(glyph.anchor);
        let along = camera.project(glyph.anchor + glyph.axis_x * glyph.height) - anchor;
        let up = camera.project(glyph.anchor + glyph.axis_y * glyph.height) - anchor;
        let (width, height) = (along.length(), up.length());
        if width > 1e-12 && height > 1e-12 {
            glyph.axis_x = along * (1.0 / width);
            glyph.axis_y = up * (1.0 / height);
            glyph.width_factor *= width / height;
            glyph.height = height;
        }
        glyph.anchor = anchor;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_inverse_undoes_the_matrix() {
        let matrix = Matrix4::translation(3.0, -2.0, 5.0)
            * Matrix4::rotation_z(0.7)
            * Matrix4::scaling(2.0, 3.0, 0.5);
        let inverse = affine_inverse(&matrix).unwrap();
        let point = Vector3::new(1.5, -4.0, 2.0);
        let back = inverse.transform_point(matrix.transform_point(point));
        assert!((back - point).length() < 1e-12);
        assert!(affine_inverse(&Matrix4::scaling(1.0, 0.0, 1.0)).is_none());
    }

    #[test]
    fn local_z_half_space_follows_the_matrix() {
        // Local z is world x minus 4.
        let mut to_local = Matrix4::zero();
        to_local.m[0][1] = 1.0;
        to_local.m[1][2] = 1.0;
        to_local.m[2][0] = 1.0;
        to_local.m[2][3] = -4.0;
        to_local.m[3][3] = 1.0;
        let above = local_z_half_space(&to_local, 2.0, 1.0);
        assert!(above.holds(Vector3::new(6.5, 0.0, 0.0)));
        assert!(!above.holds(Vector3::new(5.5, 0.0, 0.0)));
        let below = local_z_half_space(&to_local, 2.0, -1.0);
        assert!(below.holds(Vector3::new(5.5, 0.0, 0.0)));
        assert!(!below.holds(Vector3::new(6.5, 0.0, 0.0)));
    }

    #[test]
    fn a_triangle_across_the_plane_keeps_its_inner_part() {
        let plane = HalfSpace {
            normal: Vector3::new(-1.0, 0.0, 0.0),
            offset: 1.0,
        };
        let corner = |x: f64, y: f64| Corner {
            point: Vector3::new(x, y, 0.0),
            rgb: [x * 100.0, 0.0, 0.0],
            normal: Vector3::UNIT_Z,
            uv: [x as f32, y as f32],
        };
        let parts = cut_triangle(
            [corner(0.0, 0.0), corner(2.0, 0.0), corner(0.0, 2.0)],
            &plane,
        );
        assert_eq!(parts.len(), 2, "a quadrilateral, as two triangles");
        let area: f64 = parts
            .iter()
            .map(|part| {
                let (a, b, c) = (part[0].point, part[1].point, part[2].point);
                (b - a).cross(&(c - a)).length() / 2.0
            })
            .sum();
        assert!((area - 1.5).abs() < 1e-12, "area {area}");
        for corner in parts.iter().flatten() {
            assert!(corner.point.x <= 1.0 + 1e-12);
            assert!((corner.rgb[0] - corner.point.x * 100.0).abs() < 1e-9);
            assert!((f64::from(corner.uv[0]) - corner.point.x).abs() < 1e-6);
        }
    }

    #[test]
    fn camera_magnifies_what_is_nearer() {
        // Plan view, twice the size on paper, camera 10 above the origin.
        let to_paper = Transform::from_scaling(Vector3::new(2.0, 2.0, 2.0));
        let camera =
            Camera::new(&to_paper, Vector3::ZERO, Vector3::new(0.0, 0.0, 10.0), 1.0).unwrap();
        let at_target = camera.project(to_paper.apply(Vector3::new(1.0, 0.0, 0.0)));
        assert!((at_target - Vector3::new(2.0, 0.0, 0.0)).length() < 1e-12);
        let nearer = camera.project(to_paper.apply(Vector3::new(1.0, 0.0, 5.0)));
        assert!((nearer.x - 4.0).abs() < 1e-12 && (nearer.z - 10.0).abs() < 1e-12);
        let farther = camera.project(to_paper.apply(Vector3::new(1.0, 0.0, -10.0)));
        assert!((farther.x - 1.0).abs() < 1e-12);
        assert!(!camera
            .visible()
            .holds(to_paper.apply(Vector3::new(0.0, 0.0, 10.0))));
        assert!(camera
            .visible()
            .holds(to_paper.apply(Vector3::new(0.0, 0.0, 9.0))));
        assert!(Camera::new(&to_paper, Vector3::ZERO, Vector3::ZERO, 1.0).is_none());
    }
}
