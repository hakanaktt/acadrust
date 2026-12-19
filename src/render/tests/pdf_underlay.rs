//! PDF underlays through the `pdf-underlay` feature: the text, the clip
//! paths, the pictures and the page boxes of a page as they reach a scene.

use super::doc;
use crate::entities::{EntityType, Underlay, UnderlayDefinition};
use crate::objects::ObjectType;
use crate::render::pdf_page::tests::{one_page, PdfWriter};
use crate::render::{compile, CompileOptions, Scene};
use crate::types::Vector3;

/// The standard font the pages of these tests write with: not embedded.
const HELVETICA: &str = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >>";

/// The scene of a drawing whose one entity is an underlay of `file`, scaled
/// by 72 so that a point of the page is a drawing unit.
fn scene_of(test: &str, file: &[u8]) -> Scene {
    scene_with(test, file, |_| {})
}

fn scene_with(test: &str, file: &[u8], edit: impl FnOnce(&mut Underlay)) -> Scene {
    let dir = std::env::temp_dir().join(format!("acadrust-pdf-underlay-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sheet.pdf"), file).unwrap();
    let mut doc = doc();
    let mut definition = UnderlayDefinition::pdf("sheet.pdf", "1");
    definition.handle = doc.allocate_handle();
    let handle = definition.handle;
    doc.objects.insert(handle, ObjectType::UnderlayDefinition(definition));
    let mut underlay = Underlay::pdf();
    underlay.definition_handle = handle;
    underlay.x_scale = 72.0;
    underlay.y_scale = 72.0;
    edit(&mut underlay);
    doc.add_entity(EntityType::Underlay(Box::new(underlay))).unwrap();
    let mut options = CompileOptions::default();
    options.resource_dirs.push(dir.clone());
    let scene = compile(&doc, &options);
    std::fs::remove_dir_all(dir).unwrap();
    scene
}

/// The box around the fills of colour `rgb`: `[min x, min y, max x, max y]`.
fn fill_bounds(scene: &Scene, rgb: [u8; 3]) -> Option<[f64; 4]> {
    let mut bounds: Option<[f64; 4]> = None;
    for point in scene.fills.iter().filter(|fill| fill.style.rgb == rgb).flat_map(|fill| &fill.triangles) {
        let b = bounds.get_or_insert([point.x, point.y, point.x, point.y]);
        *b = [b[0].min(point.x), b[1].min(point.y), b[2].max(point.x), b[3].max(point.y)];
    }
    bounds
}

/// The area of triangles in the XY plane.
fn triangle_area(triangles: &[Vector3]) -> f64 {
    triangles
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y)).abs() / 2.0)
        .sum()
}

fn listed(scene: &Scene) -> bool {
    scene.fallbacks.iter().any(|entry| entry.kind == "Underlay")
}

/// Text in a standard font the file does not embed is drawn where the text
/// matrix puts it, in its colour, and the underlay is whole.
#[test]
fn the_text_of_a_page_is_drawn_as_filled_outlines() {
    let content = b"BT /F1 20 Tf 1 0 0 rg 10 50 Td (Hi) Tj ET";
    let scene = scene_of("text", &one_page(content, HELVETICA, |_| {}));
    let bounds = fill_bounds(&scene, [255, 0, 0]).expect("the text is drawn in red");
    // "Hi" at 20 points: the H starts a little right of 10 and is about
    // 14.4 high, the two letters are some 19 wide.
    assert!(bounds[0] > 10.0 && bounds[0] < 13.0, "{bounds:?}");
    assert!(bounds[2] > 26.0 && bounds[2] < 31.0, "{bounds:?}");
    assert!((bounds[1] - 50.0).abs() < 0.5, "{bounds:?}");
    assert!(bounds[3] > 63.0 && bounds[3] < 66.0, "{bounds:?}");
    assert!(!listed(&scene), "nothing of the page is left out");
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
}

const IMAGE: &str = "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceRGB";
const SAMPLES: [u8; 12] = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];

/// A picture painted over a background and a mark painted over the picture
/// keep that order in the scene: each takes a rank after the one before,
/// and the frame of the underlay lies over them all.
#[test]
fn the_paint_order_of_a_page_becomes_the_ranks_of_the_scene() {
    let content = b"1 g 0 0 200 100 re f q 40 0 0 40 10 10 cm /I Do Q 1 0 0 rg 20 20 5 5 re f 0 0 1 RG 0 0 m 200 100 l S";
    let file = one_page(content, "/XObject << /I 5 0 R >>", |writer| {
        writer.stream(IMAGE, &SAMPLES);
    });
    let scene = scene_of("order", &file);
    let rank = |rgb: [u8; 3]| scene.fills.iter().find(|fill| fill.style.rgb == rgb).unwrap().order;
    let picture = scene.pictures[0].order;
    let diagonal = scene.strokes.iter().find(|stroke| stroke.style.rgb == [0, 0, 255]).unwrap().order;
    let frame = scene.strokes.iter().find(|stroke| stroke.style.rgb != [0, 0, 255]).unwrap().order;
    assert!(rank([255, 255, 255]) > 0);
    assert!(rank([255, 255, 255]) < picture, "the picture lies over the background");
    // The mark and the line share a rank above the picture: a rank paints
    // its fills, then its strokes.
    assert!(rank([255, 0, 0]) > picture, "the mark lies over the picture");
    assert_eq!(diagonal, rank([255, 0, 0]));
    assert_eq!(frame, diagonal, "the frame ranks with the last layer");
    assert!(!listed(&scene));
}

/// What a clip path of the page leaves of a picture keeps its pixels in
/// place: each corner of the part has the texture coordinate of that point
/// of the whole picture.
#[test]
fn a_clipped_picture_keeps_its_pixels_in_place() {
    let content = b"q 10 10 m 50 10 l 10 50 l h W n 40 0 0 40 10 10 cm /I Do Q";
    let file = one_page(content, "/XObject << /I 5 0 R >>", |writer| {
        writer.stream(IMAGE, &SAMPLES);
    });
    let scene = scene_of("clipped-picture", &file);
    let picture = &scene.pictures[0];
    assert_eq!((picture.width, picture.height), (2, 2));
    assert_eq!(picture.triangles.len(), picture.uvs.len());
    assert!((triangle_area(&picture.triangles) - 800.0).abs() < 1e-6);
    for (point, uv) in picture.triangles.iter().zip(&picture.uvs) {
        let wanted = [(point.x - 10.0) / 40.0, 1.0 - (point.y - 10.0) / 40.0];
        assert!((f64::from(uv[0]) - wanted[0]).abs() < 1e-6 && (f64::from(uv[1]) - wanted[1]).abs() < 1e-6, "{point:?} {uv:?}");
    }
}

/// The constant alpha of the page multiplies with the fade of the underlay.
#[test]
fn the_alpha_of_the_page_and_the_fade_of_the_underlay_multiply() {
    let file = one_page(
        b"/GS gs 0 0 1 rg 0 0 10 10 re f q 20 0 0 20 50 50 cm /I Do Q",
        "/ExtGState << /GS << /ca 0.5 >> >> /XObject << /I 5 0 R >>",
        |writer| {
            writer.stream(IMAGE, &SAMPLES);
        },
    );
    let scene = scene_with("alpha", &file, |underlay| underlay.fade = 50);
    let fill = scene.fills.iter().find(|fill| fill.style.rgb != [255, 255, 255]).unwrap();
    assert!((fill.style.opacity - 0.25).abs() < 0.01, "{}", fill.style.opacity);
    assert!((scene.pictures[0].opacity - 0.25).abs() < 0.01, "{}", scene.pictures[0].opacity);
}

/// A shading painted as one colour makes the underlay an approximation.
#[test]
fn a_stand_in_for_a_shading_lists_the_underlay() {
    let shading = "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 40 0] \
                   /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >>";
    let file = one_page(b"q 0 0 40 40 re W n /S sh Q", &format!("/Shading << /S {shading} >>"), |_| {});
    let scene = scene_of("shading", &file);
    assert_eq!(scene.fills.len(), 1);
    assert!(listed(&scene));
    assert!(scene.skipped.is_empty());
}

/// A page the interpreter ends at one of its limits is drawn as the
/// built-in reader read it, whole and without its text, and the scene says
/// which reader drew it and why.
#[test]
fn a_page_the_interpreter_does_not_finish_is_the_built_in_readers() {
    let mut content = b"0 0 m 9 9 l S BT /F1 10 Tf ".to_vec();
    for _ in 0..40_000 {
        content.extend_from_slice(b"1 0 0 1 0 0 Tm (mmmmmmmmmmmmmmmm) Tj\n");
    }
    content.extend_from_slice(b"ET 0 0 m 5 5 l S");
    let scene = scene_of("limit", &one_page(&content, HELVETICA, |_| {}));
    assert_eq!(scene.strokes.len(), 3, "both lines and the frame");
    assert!(scene.fills.is_empty());
    assert!(listed(&scene));
    assert_eq!(
        scene.skipped.iter().map(|entry| entry.reason.as_str()).collect::<Vec<_>>(),
        ["pdf page was drawn by the built-in reader: pdf page ran into the limits of the interpreter"]
    );
}

/// A page turned by `/Rotate` and cut by its crop box is placed by the box
/// that shows: its frame is that box, turned, from the insertion point.
#[test]
fn the_frame_of_a_turned_and_cropped_page_is_the_box_that_shows() {
    let mut writer = PdfWriter::new();
    writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
    writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    writer.object(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /CropBox [20 10 120 60] /Rotate 90 /Contents 4 0 R >>");
    writer.stream("", b"1 0 0 RG 20 10 m 120 10 l S");
    let scene = scene_of("turned", &writer.finish());
    // The crop box is 100 by 50; turned it is 50 wide and 100 high.
    let frame = scene.strokes.iter().find(|stroke| stroke.style.rgb != [255, 0, 0]).unwrap();
    let (xs, ys): (Vec<f64>, Vec<f64>) = frame.points.iter().map(|point| (point.x, point.y)).unzip();
    let span = |values: &[f64]| (values.iter().copied().fold(f64::MAX, f64::min), values.iter().copied().fold(f64::MIN, f64::max));
    assert_eq!((span(&xs), span(&ys)), ((0.0, 50.0), (0.0, 100.0)));
    // The lower edge of the crop box runs down the left side.
    let edge = scene.strokes.iter().find(|stroke| stroke.style.rgb == [255, 0, 0]).unwrap();
    let ends = (edge.points[0], edge.points[edge.points.len() - 1]);
    assert!((ends.0.x, ends.0.y, ends.1.x, ends.1.y) == (0.0, 100.0, 0.0, 0.0), "{ends:?}");
}
