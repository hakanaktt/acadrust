//! A clipped picture's boundary is in its pixels, counted from the top left
//! with the first pixel's middle at 0: the whole picture is -0.5 to size - 0.5.
#![cfg(feature = "render")]

use acadrust::entities::{ClipBoundary, ClipMode, EntityType, ImageDisplayFlags, RasterImage};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::types::{Vector2, Vector3};
use acadrust::CadDocument;

/// Deletes the file when the test is done with it, passed or not.
struct TempFile(std::path::PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _gone: std::io::Result<()> = std::fs::remove_file(&self.0);
    }
}

/// A 24 bit BMP, `width` by `height`, all white.
fn picture_file(width: u32, height: u32) -> std::path::PathBuf {
    let stride = (width * 3).div_ceil(4) * 4;
    let size = 54 + stride * height;
    let mut bytes = vec![255u8; size as usize];
    bytes[..54].fill(0);
    bytes[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, size), (10, 54), (14, 40), (18, width), (22, height)] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[26] = 1;
    bytes[28] = 24;
    let path = std::env::temp_dir().join(format!(
        "acadrust-clip-{}-{width}x{height}-{:?}.bmp",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A picture 100 by 80 pixels, one drawing unit a pixel, its bottom left at the
/// origin, clipped to `boundary`.
fn picture(boundary: ClipBoundary) -> RasterImage {
    let file = picture_file(100, 80);
    let mut image = RasterImage::new(file.to_str().unwrap(), Vector3::ZERO, 100.0, 80.0);
    image.u_vector = Vector3::UNIT_X;
    image.v_vector = Vector3::UNIT_Y;
    image.clip_boundary = boundary;
    image.clipping_enabled = true;
    image.flags |= ImageDisplayFlags::USE_CLIPPING_BOUNDARY | ImageDisplayFlags::SHOW_IMAGE;
    image
}

fn draw(image: RasterImage) -> Scene {
    let _file = TempFile(image.file_path.clone().into());
    let mut document = CadDocument::new();
    document.add_entity(EntityType::RasterImage(Box::new(image))).unwrap();
    compile(&document, &CompileOptions { follow_saved_paths: true, ..CompileOptions::default() })
}

/// Left, bottom, right, top of `points`.
fn extent(points: impl IntoIterator<Item = (f64, f64)>) -> [f64; 4] {
    points.into_iter().fold(
        [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY],
        |[l, b, r, t], (x, y)| [l.min(x), b.min(y), r.max(x), t.max(y)],
    )
}

fn close(found: [f64; 4], wanted: [f64; 4]) {
    assert!(
        found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-6),
        "{found:?} is not {wanted:?}"
    );
}

/// Where the picture is drawn and what part of it, from the top left.
fn shown(scene: &Scene) -> ([f64; 4], [f64; 4]) {
    let picture = &scene.pictures[0];
    (
        extent(picture.triangles.iter().map(|p| (p.x, p.y))),
        extent(picture.uvs.iter().map(|uv| (f64::from(uv[0]), f64::from(uv[1])))),
    )
}

/// Whether `triangles` cover (x, y).
fn covers(scene: &Scene, x: f64, y: f64) -> bool {
    scene.pictures[0].triangles.as_chunks::<3>().0.iter().any(|t| {
        let side = |a: Vector3, b: Vector3| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
        let sides = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
        sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)
    })
}

/// 10 to 30 across, 60 to 75 down.
fn low_strip() -> ClipBoundary {
    ClipBoundary::rectangular(Vector2::new(9.5, 59.5), Vector2::new(29.5, 74.5))
}

#[test]
fn a_rectangle_is_measured_from_the_top() {
    let (place, part) = shown(&draw(picture(low_strip())));
    close(place, [10.0, 5.0, 30.0, 20.0]);
    close(part, [0.1, 0.75, 0.3, 0.9375]);
}

#[test]
fn a_polygon_is_measured_from_the_top() {
    let corners = [(9.5, -0.5), (49.5, 19.5), (9.5, 39.5)].map(|(x, y)| Vector2::new(x, y));
    let scene = draw(picture(ClipBoundary::polygonal(corners.to_vec())));
    let (place, part) = shown(&scene);
    close(place, [10.0, 40.0, 50.0, 80.0]);
    close(part, [0.1, 0.0, 0.5, 0.5]);
    assert!(covers(&scene, 45.0, 60.0));
    assert!(!covers(&scene, 45.0, 75.0));
}

#[test]
fn a_turned_picture_is_clipped_in_its_own_pixels() {
    let mut image = picture(low_strip());
    image.u_vector = Vector3::UNIT_Y;
    image.v_vector = Vector3::new(-1.0, 0.0, 0.0);
    let (place, part) = shown(&draw(image));
    close(place, [-20.0, 10.0, -5.0, 30.0]);
    close(part, [0.1, 0.75, 0.3, 0.9375]);
}

#[test]
fn inside_out_leaves_the_hole_where_the_boundary_is() {
    let mut boundary = low_strip();
    boundary.clip_mode = ClipMode::Inside;
    let scene = draw(picture(boundary));
    let (place, part) = shown(&scene);
    close(place, [0.0, 0.0, 100.0, 80.0]);
    close(part, [0.0, 0.0, 1.0, 1.0]);
    assert!(!covers(&scene, 20.0, 12.0), "the hole is filled");
    assert!(covers(&scene, 20.0, 68.0), "the mirror of the hole is left out");
}

/// The extents of each closed outline drawn, smallest first.
fn frames(scene: &Scene) -> Vec<[f64; 4]> {
    let mut frames: Vec<_> = scene
        .strokes
        .iter()
        .map(|stroke| extent(stroke.points.iter().map(|p| (p.x, p.y))))
        .collect();
    frames.sort_by(|a, b| (a[2] - a[0]).total_cmp(&(b[2] - b[0])));
    frames
}

#[test]
fn the_frame_goes_round_the_clip() {
    let drawn = frames(&draw(picture(low_strip())));
    assert_eq!(drawn.len(), 1);
    close(drawn[0], [10.0, 5.0, 30.0, 20.0]);
}

#[test]
fn inside_out_is_framed_round_both() {
    let mut boundary = low_strip();
    boundary.clip_mode = ClipMode::Inside;
    let drawn = frames(&draw(picture(boundary)));
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    close(drawn[0], [10.0, 5.0, 30.0, 20.0]);
    close(drawn[1], [0.0, 0.0, 100.0, 80.0]);
}

#[test]
fn a_clip_that_is_off_leaves_the_frame_round_the_picture() {
    let mut image = picture(low_strip());
    image.clipping_enabled = false;
    let drawn = frames(&draw(image));
    assert_eq!(drawn.len(), 1);
    close(drawn[0], [0.0, 0.0, 100.0, 80.0]);
}
