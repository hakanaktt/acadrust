use super::*;
use crate::render::pdf_page::tests::{one_page, PdfWriter};

/// The standard font these pages write with: not embedded.
const HELVETICA: &str = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >>";

fn read(file: Vec<u8>) -> PdfVectors {
    read_page(file, 0, &FontLibrary::new()).unwrap()
}

fn page(content: &[u8]) -> PdfVectors {
    read(one_page(content, "", |_| {}))
}

fn with(content: &[u8], resources: &str, extra: impl FnOnce(&mut PdfWriter)) -> PdfVectors {
    read(one_page(content, resources, extra))
}

/// A one-page file whose page dictionary holds `entries` beside its
/// content, object 4.
fn boxed(entries: &str, content: &[u8]) -> Vec<u8> {
    let mut writer = PdfWriter::new();
    writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
    writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    writer.object(format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R {entries} >>").as_bytes());
    writer.stream("", content);
    writer.finish()
}

fn area(triangles: &[Pt]) -> f64 {
    triangles
        .as_chunks::<3>()
        .0
        .iter()
        .map(|triangle| ring_area(triangle).abs())
        .sum()
}

fn fill_area(fills: &[PdfFill]) -> f64 {
    fills.iter().map(|fill| area(&fill.triangles)).sum()
}

fn fill_bounds(fills: &[PdfFill]) -> [f64; 4] {
    bounds_of(fills.iter().flat_map(|fill| fill.triangles.iter().copied()))
}

/// The same point, as far as the single precision of the interpreter's
/// text state tells.
fn near(a: Pt, b: Pt) -> bool {
    (a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5
}

fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

// ───────────────────────────── paths ─────────────────────────────

#[test]
fn paths_keep_their_coordinates_colours_widths_and_rules() {
    let vectors = page(
        b"1 0 0 RG 2 w 10 10 m 40 10 l S 0 0 1 rg 50 50 20 10 re f \
          q 3 0 0 3 0 0 cm 0 1 1 0 K 1 1 m 2 1 l S Q \
          0 g 100 0 30 30 re 110 10 10 10 re f* 150 0 30 30 re 160 10 10 10 re f",
    );
    assert_eq!(vectors.strokes.len(), 2);
    assert_eq!(vectors.strokes[0].points, vec![(10.0, 10.0), (40.0, 10.0)]);
    assert_eq!(
        (vectors.strokes[0].rgb, vectors.strokes[0].width),
        ([255, 0, 0], 2.0)
    );
    // A width follows the matrix it is drawn under; CMYK comes as sRGB.
    assert!(near(vectors.strokes[1].points[1], (6.0, 3.0)));
    assert!((vectors.strokes[1].width - 6.0).abs() < 1e-6);
    let [r, g, b] = vectors.strokes[1].rgb;
    assert!(r > 200 && g < 80 && b < 80, "{:?}", vectors.strokes[1].rgb);
    assert_eq!(vectors.fills.len(), 3);
    assert_eq!(vectors.fills[0].rgb, [0, 0, 255]);
    assert!((area(&vectors.fills[0].triangles) - 200.0).abs() < 1e-6);
    // Even-odd leaves the inner square out, non-zero fills it.
    assert!((area(&vectors.fills[1].triangles) - 800.0).abs() < 1e-6);
    assert!((area(&vectors.fills[2].triangles) - 900.0).abs() < 1e-6);
    assert_eq!(
        (vectors.text_runs, vectors.approximations, vectors.truncated),
        (0, 0, false)
    );
    assert_eq!(vectors.media_max, (200.0, 100.0));
}

#[test]
fn a_dash_pattern_cuts_a_stroke_into_its_dashes() {
    let vectors =
        page(b"[3 2] 0 d 0 5 m 10 5 l S [3 2] 1 d 0 9 m 10 9 l S [4] 0 d 0 20 m 10 20 l S");
    let spans: Vec<(f64, f64, f64)> = vectors
        .strokes
        .iter()
        .map(|stroke| {
            (
                stroke.points[0].1,
                stroke.points[0].0,
                stroke.points[stroke.points.len() - 1].0,
            )
        })
        .collect();
    let expected = [
        (5.0, 0.0, 3.0),
        (5.0, 5.0, 8.0),
        // The pattern starts one unit in.
        (9.0, 0.0, 2.0),
        (9.0, 4.0, 7.0),
        (9.0, 9.0, 10.0),
        // One number is a dash and a gap of that length.
        (20.0, 0.0, 4.0),
        (20.0, 8.0, 10.0),
    ];
    assert_eq!(spans.len(), expected.len(), "{spans:?}");
    for (found, wanted) in spans.iter().zip(expected) {
        assert!(
            (found.0 - wanted.0).abs() < 1e-6
                && (found.1 - wanted.1).abs() < 1e-6
                && (found.2 - wanted.2).abs() < 1e-6,
            "{spans:?}"
        );
    }
    assert_eq!(vectors.approximations, 0);
}

#[test]
fn constant_alpha_is_the_opacity_of_what_is_painted() {
    let vectors = with(
        b"/GS gs 0 0 10 10 re f 0 0 m 5 5 l S",
        "/ExtGState << /GS << /Type /ExtGState /ca 0.5 /CA 0.25 >> >>",
        |_| {},
    );
    assert!((vectors.fills[0].opacity - 0.5).abs() < 0.01);
    assert!((vectors.strokes[0].opacity - 0.25).abs() < 0.01);
    assert_eq!(page(b"0 0 10 10 re f").fills[0].opacity, 1.0);
}

// ───────────────────────────── clips ─────────────────────────────

#[test]
fn a_clip_path_cuts_fills_and_strokes_to_its_shape() {
    // A triangle: half of the square it lies in.
    let vectors = page(b"0 0 m 20 0 l 0 20 l h W n 0 0 20 20 re f 0 5 m 20 5 l S");
    assert!((fill_area(&vectors.fills) - 200.0).abs() < 1e-6);
    assert_eq!(vectors.strokes.len(), 1);
    let points = &vectors.strokes[0].points;
    assert!(
        near(points[0], (0.0, 5.0)) && near(points[points.len() - 1], (15.0, 5.0)),
        "{points:?}"
    );
    assert_eq!(vectors.approximations, 0);

    // A square with a hole, even-odd: the hole cuts the line in two.
    let vectors = page(b"0 0 30 30 re 10 10 10 10 re W* n 0 0 30 30 re f 0 15 m 30 15 l S");
    assert!((fill_area(&vectors.fills) - 800.0).abs() < 1e-6);
    let spans: Vec<(f64, f64)> = vectors
        .strokes
        .iter()
        .map(|stroke| (stroke.points[0].0, stroke.points[stroke.points.len() - 1].0))
        .collect();
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert!(
        (spans[0].0, spans[0].1) == (0.0, 10.0) && (spans[1].0, spans[1].1) == (20.0, 30.0),
        "{spans:?}"
    );

    // Clips nest, and end with the state they were set in.
    let vectors = page(
        b"q 0 0 20 20 re W n q 10 10 20 20 re W n 0 0 99 99 re f Q 0 0 99 99 re f Q 0 0 5 5 re f",
    );
    let areas: Vec<f64> = vectors
        .fills
        .iter()
        .map(|fill| area(&fill.triangles))
        .collect();
    assert!(
        (areas[0] - 100.0).abs() < 1e-6
            && (areas[1] - 400.0).abs() < 1e-6
            && (areas[2] - 25.0).abs() < 1e-6,
        "{areas:?}"
    );
    assert_eq!(fill_bounds(&vectors.fills[..1]), [10.0, 10.0, 20.0, 20.0]);
}

#[test]
fn a_curved_clip_path_is_followed_and_a_huge_one_clips_by_its_box() {
    // A circle of radius 10 about (20, 20), four curves.
    let k = 5.5228;
    let circle = format!(
        "30 20 m 30 {a} {a} 30 20 30 c {b} 30 10 {a} 10 20 c 10 {b} {b} 10 20 10 c {a} 10 30 {b} 30 20 c h W n 0 0 99 99 re f",
        a = 20.0 + k,
        b = 20.0 - k
    );
    let vectors = page(circle.as_bytes());
    let found = fill_area(&vectors.fills);
    assert!(
        (found - std::f64::consts::PI * 100.0).abs() < 3.0,
        "{found}"
    );
    assert_eq!(vectors.approximations, 0);

    use std::fmt::Write;
    // A saw of ten thousand teeth between y 0 and 10: its box is 50 high.
    let mut saw = String::from("0 50 m ");
    for tooth in 0..5000 {
        let x = f64::from(tooth) * 0.02;
        write!(saw, "{x} 0 l {} 10 l ", x + 0.01).unwrap();
    }
    saw.push_str("100 50 l h W n 0 0 100 50 re f");
    let vectors = page(saw.as_bytes());
    assert_eq!(vectors.approximations, 1);
    assert!((fill_area(&vectors.fills) - 5000.0).abs() < 1e-6);
}

// ───────────────────────────── text ─────────────────────────────

#[test]
fn text_follows_its_render_mode() {
    let text = |mode: &str| {
        with(
            format!("BT /F1 20 Tf {mode} Tr 0 0 1 rg 1 0 0 RG 10 50 Td (Hi) Tj ET 0 1 0 rg 0 0 200 100 re f").as_bytes(),
            HELVETICA,
            |_| {},
        )
    };
    let blue = |vectors: &PdfVectors| {
        vectors
            .fills
            .iter()
            .filter(|fill| fill.rgb == [0, 0, 255])
            .count()
    };
    let green: fn(&PdfVectors) -> f64 = |vectors| {
        vectors
            .fills
            .iter()
            .filter(|fill| fill.rgb == [0, 255, 0])
            .map(|fill| area(&fill.triangles))
            .sum()
    };
    // Filled: one fill a glyph, no outline.
    let filled = text("0");
    assert_eq!((blue(&filled), filled.strokes.len()), (2, 0));
    assert!((green(&filled) - 20_000.0).abs() < 1e-6);
    // Stroked: the outlines in the stroke colour, the i in two rings.
    let stroked = text("1");
    assert_eq!(blue(&stroked), 0);
    assert_eq!(stroked.strokes.len(), 3);
    assert!(stroked
        .strokes
        .iter()
        .all(|stroke| stroke.rgb == [255, 0, 0]));
    assert!(stroked
        .strokes
        .iter()
        .all(|stroke| stroke.points.first() == stroke.points.last()));
    // Both.
    let both = text("2");
    assert_eq!((blue(&both), both.strokes.len()), (2, 3));
    // Invisible: nothing, and nothing left out.
    let hidden = text("3");
    assert_eq!(
        (blue(&hidden), hidden.strokes.len(), hidden.text_runs),
        (0, 0, 0)
    );
    assert!((green(&hidden) - 20_000.0).abs() < 1e-6);
    // Clip: no text, and what follows shows inside the letters only.
    let clip = text("7");
    assert_eq!((blue(&clip), clip.strokes.len()), (0, 0));
    let inside = green(&clip);
    let letters = fill_area(&filled.fills) - 20_000.0;
    assert!(
        inside > 1.0 && (inside - letters).abs() < 0.05 * letters,
        "{inside} {letters}"
    );
    // Fill and clip.
    let both = text("4");
    assert_eq!(blue(&both), 2);
    assert!((green(&both) - letters).abs() < 0.05 * letters);
}

#[test]
fn text_is_placed_by_the_text_matrix_and_the_spacing() {
    // Twice as wide, on a line that rises 90 degrees.
    let vectors = with(
        b"BT /F1 10 Tf 0 2 -1 0 50 20 Tm (H) Tj ET",
        HELVETICA,
        |_| {},
    );
    let bounds = fill_bounds(&vectors.fills);
    // An H of Helvetica at 10 points is 7.2 high and about 5.7 wide.
    assert!(
        (bounds[2] - 50.0).abs() < 0.2 && (bounds[0] - 42.8).abs() < 0.3,
        "{bounds:?}"
    );
    assert!(
        bounds[1] > 20.0 && bounds[3] - bounds[1] > 10.0 && bounds[3] - bounds[1] < 12.5,
        "{bounds:?}"
    );

    // `TJ` moves by thousandths of the size, `Tc` adds to each advance.
    let plain = with(b"BT /F1 10 Tf 0 0 Td (HH) Tj ET", HELVETICA, |_| {});
    let kerned = with(
        b"BT /F1 10 Tf 0 0 Td [(H) -1000 (H)] TJ ET",
        HELVETICA,
        |_| {},
    );
    let spaced = with(b"BT /F1 10 Tf 3 Tc 0 0 Td (HH) Tj ET", HELVETICA, |_| {});
    let right = |vectors: &PdfVectors| fill_bounds(&vectors.fills)[2];
    assert!((right(&kerned) - right(&plain) - 10.0).abs() < 1e-3);
    assert!((right(&spaced) - right(&plain) - 3.0).abs() < 1e-3);
}

/// The ink of the `A` of the test font of the crate at 100 points with its
/// origin at (10, 20): the only letters the font has are A and B.
fn test_font_a() -> (&'static [u8], [f64; 4]) {
    let font = &include_bytes!("../../../tests/data/acadrust-test.ttf")[..];
    let parsed = fontdue::Font::from_bytes(font, fontdue::FontSettings::default()).unwrap();
    assert_ne!(parsed.lookup_glyph_index('A'), 0);
    let metrics = parsed.metrics('A', 1000.0);
    let left = 10.0 + f64::from(metrics.xmin) / 10.0;
    let bottom = 20.0 + f64::from(metrics.ymin) / 10.0;
    let ink = [
        left,
        bottom,
        left + metrics.width as f64 / 10.0,
        bottom + metrics.height as f64 / 10.0,
    ];
    (font, ink)
}

/// The raster metrics the ink is taken from are whole pixels of a 1000
/// pixel em: a quarter of a point at 100 points.
fn same_ink(found: [f64; 4], wanted: [f64; 4]) -> bool {
    found
        .iter()
        .zip(wanted)
        .all(|(found, wanted)| (found - wanted).abs() < 0.25)
}

/// The glyphs of a font the file embeds are the font's own.
#[test]
fn an_embedded_truetype_font_draws_its_own_glyphs() {
    let (font, ink) = test_font_a();
    let vectors = with(
        b"BT /F1 100 Tf 10 20 Td (A) Tj ET",
        "/Font << /F1 5 0 R >>",
        |writer| {
            writer.object(
            b"<< /Type /Font /Subtype /TrueType /BaseFont /AcadrustTest /FirstChar 65 /LastChar 65 \
              /Widths [600] /Encoding /WinAnsiEncoding /FontDescriptor 6 0 R >>",
        );
            writer.object(
            b"<< /Type /FontDescriptor /FontName /AcadrustTest /Flags 32 /FontBBox [0 -200 1000 900] \
              /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 /FontFile2 7 0 R >>",
        );
            writer.stream(&format!("/Length1 {}", font.len()), font);
        },
    );
    assert_eq!(vectors.text_runs, 0);
    let bounds = fill_bounds(&vectors.fills);
    assert!(same_ink(bounds, ink), "{bounds:?} {ink:?}");
    // Not the A of the font that stands in for one that is missing.
    let substitute = with(b"BT /F1 100 Tf 10 20 Td (A) Tj ET", HELVETICA, |_| {});
    assert!(!same_ink(fill_bounds(&substitute.fills), ink));
}

#[test]
fn a_type3_glyph_is_the_paths_of_its_procedure() {
    let vectors = with(
        b"BT /T3 10 Tf 0 1 0 rg 20 30 Td (AA) Tj ET",
        "/Font << /T3 5 0 R >>",
        |writer| {
            writer.object(
            b"<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] \
              /CharProcs << /sq 6 0 R >> /Encoding << /Type /Encoding /Differences [65 /sq] >> \
              /FirstChar 65 /LastChar 65 /Widths [1500] >>",
        );
            writer.stream("", b"1500 0 0 0 1000 1000 d1 0 0 1000 1000 re f");
        },
    );
    assert_eq!(vectors.fills.len(), 2);
    assert!(vectors.fills.iter().all(|fill| fill.rgb == [0, 255, 0]));
    let corners = |fills: &[PdfFill]| {
        let bounds = fill_bounds(fills);
        ((bounds[0], bounds[1]), (bounds[2], bounds[3]))
    };
    let first = corners(&vectors.fills[..1]);
    assert!(
        near(first.0, (20.0, 30.0)) && near(first.1, (30.0, 40.0)),
        "{first:?}"
    );
    // The second square is one advance on: 1500 thousandths of 10.
    let second = corners(&vectors.fills[1..]);
    assert!(
        near(second.0, (35.0, 30.0)) && near(second.1, (45.0, 40.0)),
        "{second:?}"
    );
}

#[test]
fn a_font_name_of_a_pdf_gives_the_family_names_to_look_for() {
    assert_eq!(family_candidates("Arial-BoldMT"), vec!["arial"]);
    assert_eq!(
        family_candidates("TimesNewRomanPS-ItalicMT"),
        vec![
            "timesnewromanps",
            "times new roman ps",
            "timesnewroman",
            "times new roman"
        ]
    );
    assert_eq!(family_candidates("Calibri,Bold"), vec!["calibri"]);
    assert_eq!(
        family_candidates("DejaVu Sans"),
        vec!["dejavu sans", "deja vu sans"]
    );
}

/// A composite font that is not embedded is taken from the fonts of the
/// compile when they hold its family, and from the embedded substitutes
/// when they do not. (The interpreter does not ask for a simple font by
/// its name: it picks a standard font for it itself.)
#[test]
fn a_composite_font_that_is_not_embedded_comes_from_the_font_library() {
    let (font, ink) = test_font_a();
    let glyph = fontdue::Font::from_bytes(font, fontdue::FontSettings::default())
        .unwrap()
        .lookup_glyph_index('A');
    let content = format!("BT /F1 100 Tf 10 20 Td <{glyph:04X}> Tj ET");
    let file = one_page(content.as_bytes(), "/Font << /F1 5 0 R >>", |writer| {
        writer.object(b"<< /Type /Font /Subtype /Type0 /BaseFont /AcadrustTest /Encoding /Identity-H /DescendantFonts [6 0 R] >>");
        writer.object(
            b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /AcadrustTest /CIDToGIDMap /Identity /DW 600 \
              /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R >>",
        );
        writer.object(
            b"<< /Type /FontDescriptor /FontName /AcadrustTest /Flags 32 /FontBBox [0 -200 1000 900] \
              /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>",
        );
    });
    let library = FontLibrary::new().add_file("acadrust-test.ttf", font.to_vec());
    let own = read_page(file.clone(), 0, &library).unwrap();
    assert!(
        same_ink(fill_bounds(&own.fills), ink),
        "{:?} {ink:?}",
        fill_bounds(&own.fills)
    );
    assert_eq!(own.text_runs, 0);
    // Without the font: a substitute, so something else or nothing in
    // that place, and no failure.
    let substitute = read_page(file, 0, &FontLibrary::new()).unwrap();
    assert!(substitute.fills.is_empty() || !same_ink(fill_bounds(&substitute.fills), ink));
}

// ───────────────────────────── pictures ─────────────────────────────

const IMAGE: &str = "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceRGB";
/// Red, green; blue, white: the first row is the top one.
const SAMPLES: [u8; 12] = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];

fn pixels(image: &PdfImage) -> (u32, u32, &[u8]) {
    match &*image.picture {
        PdfPicture::Rgba {
            width,
            height,
            pixels,
        } => (*width, *height, pixels),
        PdfPicture::Encoded(_) => panic!("the interpreter gives decoded pictures"),
    }
}

#[test]
fn an_image_is_placed_by_the_matrix_and_shared_by_its_placements() {
    let vectors = with(
        b"q 40 0 0 20 10 30 cm /I Do Q q 0 10 -10 0 100 0 cm /I Do Q",
        "/XObject << /I 5 0 R >>",
        |writer| {
            writer.stream(IMAGE, &SAMPLES);
        },
    );
    assert_eq!(vectors.images.len(), 2);
    let expected = [(10.0, 30.0), (50.0, 30.0), (50.0, 50.0), (10.0, 50.0)];
    for (found, wanted) in vectors.images[0].corners.iter().zip(expected) {
        assert!(near(*found, wanted), "{:?}", vectors.images[0].corners);
    }
    // Turned a quarter: the bottom left of the picture is at (100, 0).
    assert!(
        near(vectors.images[1].corners[0], (100.0, 0.0))
            && near(vectors.images[1].corners[1], (100.0, 10.0))
    );
    assert!(Arc::ptr_eq(
        &vectors.images[0].picture,
        &vectors.images[1].picture
    ));
    let (width, height, rgba) = pixels(&vectors.images[0]);
    assert_eq!((width, height), (2, 2));
    assert_eq!(
        rgba,
        [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]
    );
    assert!(vectors
        .images
        .iter()
        .all(|image| image.region.is_none() && image.opacity == 1.0));
    assert_eq!(vectors.unsupported_images, 0);
}

#[test]
fn masks_become_the_alpha_of_a_picture() {
    // A soft mask: the alpha of each pixel.
    let vectors = with(
        b"q 20 0 0 20 0 0 cm /I Do Q",
        "/XObject << /I 5 0 R >>",
        |writer| {
            writer.stream(&format!("{IMAGE} /SMask 6 0 R"), &SAMPLES);
            writer.stream(
                "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray",
                &[255, 128, 0, 64],
            );
        },
    );
    let (_, _, rgba) = pixels(&vectors.images[0]);
    assert_eq!([rgba[3], rgba[7], rgba[11], rgba[15]], [255, 128, 0, 64]);
    assert_eq!(vectors.approximations, 0);

    // A colour key: green is left out.
    let vectors = with(
        b"q 20 0 0 20 0 0 cm /I Do Q",
        "/XObject << /I 5 0 R >>",
        |writer| {
            writer.stream(&format!("{IMAGE} /Mask [0 0 255 255 0 0]"), &SAMPLES);
        },
    );
    let (_, _, rgba) = pixels(&vectors.images[0]);
    assert_eq!([rgba[3], rgba[7], rgba[11], rgba[15]], [255, 0, 255, 255]);

    // A stencil paints the fill colour where its bits are 0.
    let vectors = with(
        b"0 0 1 rg q 20 0 0 20 0 0 cm /I Do Q",
        "/XObject << /I 5 0 R >>",
        |writer| {
            writer.stream(
                "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 1 /ImageMask true",
                &[0b0100_0000, 0b1000_0000],
            );
        },
    );
    let (width, height, rgba) = pixels(&vectors.images[0]);
    assert_eq!((width, height), (2, 2));
    assert_eq!(
        rgba,
        [0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255]
    );
}

#[test]
fn a_clip_path_leaves_a_part_of_a_picture() {
    let vectors = with(
        b"q 0 0 m 20 0 l 0 20 l h W n 20 0 0 20 0 0 cm /I Do Q q 0 0 5 5 re W n 20 0 0 20 50 50 cm /I Do Q",
        "/XObject << /I 5 0 R >>",
        |writer| {
            writer.stream(IMAGE, &SAMPLES);
        },
    );
    // The second lies outside its clip altogether.
    assert_eq!(vectors.images.len(), 1);
    let region = vectors.images[0]
        .region
        .as_ref()
        .expect("the picture is cut");
    assert!((area(region) - 200.0).abs() < 1e-6);
    assert_eq!(vectors.images[0].corners[2], (20.0, 20.0));
}

#[test]
fn group_alpha_reaches_the_picture_and_a_blend_mode_is_counted() {
    let vectors = with(
        b"/GS gs q 20 0 0 20 0 0 cm /I Do Q /BM gs 0 0 5 5 re f",
        "/XObject << /I 5 0 R >> /ExtGState << /GS << /ca 0.5 >> /BM << /BM /Multiply >> >>",
        |writer| {
            writer.stream(IMAGE, &SAMPLES);
        },
    );
    assert!((vectors.images[0].opacity - 0.5).abs() < 0.01);
    assert_eq!(vectors.fills.len(), 1);
    assert_eq!(vectors.approximations, 1);
}

// ───────────────────────────── paint order ─────────────────────────────

#[test]
fn what_is_painted_later_lies_in_a_layer_above() {
    let vectors = with(
        b"0 0 200 100 re f 0 0 m 9 9 l S q 20 0 0 20 0 0 cm /I Do Q 1 0 0 rg 0 0 5 5 re f 0 0 m 5 5 l S 0 0 3 3 re f",
        "/XObject << /I 5 0 R >>",
        |writer| {
            writer.stream(IMAGE, &SAMPLES);
        },
    );
    // A fill and a stroke share a layer, in which the stroke lies on top;
    // the picture after them, what follows a picture, and the fill after a
    // stroke start new ones.
    assert_eq!(
        vectors
            .fills
            .iter()
            .map(|fill| fill.layer)
            .collect::<Vec<_>>(),
        [0, 2, 3]
    );
    assert_eq!(
        vectors
            .strokes
            .iter()
            .map(|stroke| stroke.layer)
            .collect::<Vec<_>>(),
        [0, 2]
    );
    assert_eq!(vectors.images[0].layer, 1);

    // What blends has a layer of its own, and so has what follows it.
    let vectors = with(
        b"0 0 9 9 re f /GS gs 0 0 5 5 re f 0 0 4 4 re f /Full gs 0 0 3 3 re f",
        "/ExtGState << /GS << /ca 0.5 >> /Full << /ca 1 >> >>",
        |_| {},
    );
    assert_eq!(
        vectors
            .fills
            .iter()
            .map(|fill| fill.layer)
            .collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
}

// ───────────────────────────── shadings and patterns ─────────────────────────────

#[test]
fn a_shading_and_a_tiling_pattern_paint_one_colour_and_are_counted() {
    // An axial shading from red to blue across a square.
    let shading = "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 40 0] \
                   /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >>";
    let vectors = with(
        b"q 0 0 40 40 re W n /S sh Q",
        &format!("/Shading << /S {shading} >>"),
        |_| {},
    );
    assert_eq!(vectors.fills.len(), 1);
    assert!((fill_area(&vectors.fills) - 1600.0).abs() < 1e-6);
    let [r, g, b] = vectors.fills[0].rgb;
    assert!(
        (100..156).contains(&r) && g < 10 && (100..156).contains(&b),
        "{:?}",
        vectors.fills[0].rgb
    );
    assert_eq!(vectors.approximations, 1);

    // The same as a pattern colour of a path.
    let vectors = with(
        b"/Pattern cs /P scn 0 0 40 40 re f",
        &format!("/Pattern << /P << /PatternType 2 /Shading {shading} >> >>"),
        |_| {},
    );
    let [r, _, b] = vectors.fills[0].rgb;
    assert!(
        (100..156).contains(&r) && (100..156).contains(&b),
        "{:?}",
        vectors.fills[0].rgb
    );
    assert_eq!(vectors.approximations, 1);

    // A cell of 10 by 10 with a green square of 5 by 5: a quarter of ink.
    let vectors = with(
        b"/Pattern cs /P scn 0 0 40 40 re f",
        "/Pattern << /P 5 0 R >>",
        |writer| {
            writer.stream(
            "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 /Resources << >>",
            b"0 1 0 rg 0 0 5 5 re f",
        );
        },
    );
    assert_eq!(vectors.fills.len(), 1);
    assert_eq!(vectors.fills[0].rgb, [0, 255, 0]);
    assert!(
        (vectors.fills[0].opacity - 0.25).abs() < 0.01,
        "{}",
        vectors.fills[0].opacity
    );
    assert!((fill_area(&vectors.fills) - 1600.0).abs() < 1e-6);
    assert_eq!(vectors.approximations, 1);
}

// ───────────────────────────── the page ─────────────────────────────

#[test]
fn the_page_is_its_crop_box_turned_and_scaled() {
    let line = b"10 20 m 60 20 l S";
    let ends = |vectors: &PdfVectors| {
        let points = &vectors.strokes[0].points;
        (points[0], points[points.len() - 1])
    };
    // No crop box, no rotation: page coordinates from the corner of the
    // media box, as the built-in reader gives them.
    let plain = read(boxed("/MediaBox [5 5 205 105]", line));
    let built_in =
        crate::render::pdf_page::read_page(&boxed("/MediaBox [5 5 205 105]", line), 0).unwrap();
    assert_eq!(plain.media_max, (200.0, 100.0));
    assert_eq!(ends(&plain), ((5.0, 15.0), (55.0, 15.0)));
    let moved = |point: Pt| {
        (
            point.0 - built_in.media_min.0,
            point.1 - built_in.media_min.1,
        )
    };
    assert_eq!(
        ends(&plain),
        (
            moved(built_in.strokes[0].points[0]),
            moved(built_in.strokes[0].points[1])
        )
    );
    assert_eq!(
        (plain.media_max.0, plain.media_max.1),
        (
            built_in.media_max.0 - built_in.media_min.0,
            built_in.media_max.1 - built_in.media_min.1
        )
    );

    // The crop box is the page, and what lies outside it is cut off.
    let cropped = read(boxed(
        "/MediaBox [0 0 200 100] /CropBox [20 10 50 60]",
        line,
    ));
    assert_eq!(cropped.media_max, (30.0, 50.0));
    assert_eq!(ends(&cropped), ((0.0, 10.0), (30.0, 10.0)));

    // Turned clockwise: the left end of the line is at the top.
    let turned = read(boxed("/MediaBox [0 0 200 100] /Rotate 90", line));
    assert_eq!(turned.media_max, (100.0, 200.0));
    let (from, to) = ends(&turned);
    assert!(
        near(from, (20.0, 190.0)) && near(to, (20.0, 140.0)),
        "{from:?} {to:?}"
    );
    let (from, to) = ends(&read(boxed("/MediaBox [0 0 200 100] /Rotate 180", line)));
    assert!(
        near(from, (190.0, 80.0)) && near(to, (140.0, 80.0)),
        "{from:?} {to:?}"
    );
    let (from, to) = ends(&read(boxed("/MediaBox [0 0 200 100] /Rotate 270", line)));
    assert!(
        near(from, (80.0, 10.0)) && near(to, (80.0, 60.0)),
        "{from:?} {to:?}"
    );

    // A user unit of two seventy-seconds of an inch.
    let doubled = read(boxed("/MediaBox [0 0 200 100] /UserUnit 2", line));
    assert_eq!(doubled.media_max, (400.0, 200.0));
    assert_eq!(ends(&doubled), ((20.0, 40.0), (120.0, 40.0)));
    assert_eq!(doubled.strokes[0].width, 2.0);
}

#[test]
fn optional_content_shows_as_the_default_configuration_says() {
    let mut writer = PdfWriter::new();
    writer.object(b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R 6 0 R] /D << /OFF [6 0 R] >> >> >>");
    writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    writer.object(
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R \
          /Resources << /Properties << /On 5 0 R /Off 6 0 R >> >> >>",
    );
    writer.stream(
        "",
        b"/OC /On BDC 0 0 m 10 0 l S EMC /OC /Off BDC 0 5 m 10 5 l S EMC 0 9 m 10 9 l S",
    );
    writer.object(b"<< /Type /OCG /Name (shown) >>");
    writer.object(b"<< /Type /OCG /Name (hidden) >>");
    let vectors = read(writer.finish());
    let rows: Vec<f64> = vectors
        .strokes
        .iter()
        .map(|stroke| stroke.points[0].1)
        .collect();
    assert_eq!(rows, [0.0, 9.0]);
}

#[test]
fn annotations_are_not_drawn() {
    let mut writer = PdfWriter::new();
    writer.object(b"<< /Type /Catalog /Pages 2 0 R >>");
    writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    writer.object(
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Annots [5 0 R] >>",
    );
    writer.stream("", b"0 0 m 10 0 l S");
    writer.object(b"<< /Type /Annot /Subtype /Square /Rect [0 0 50 50] /AP << /N 6 0 R >> >>");
    writer.stream("/Subtype /Form /BBox [0 0 50 50]", b"0 0 50 50 re f");
    let vectors = read(writer.finish());
    assert_eq!((vectors.strokes.len(), vectors.fills.len()), (1, 0));
}

// ───────────────────────────── limits and failures ─────────────────────────────

/// Eight forms that draw the next one a thousand times each.
fn form_bomb() -> Vec<u8> {
    let names: String = (0..8)
        .map(|index| format!("/F{index} {} 0 R ", index + 5))
        .collect();
    let mut content = b"0 0 m 9 9 l S ".to_vec();
    content.extend(b"/F0 Do ".repeat(1000));
    content.extend(b"0 0 m 5 5 l S");
    one_page(&content, &format!("/XObject << {names} >>"), |writer| {
        for index in 0..8 {
            let next = (index + 1).min(7);
            writer.stream(
                &format!("/Subtype /Form /BBox [0 0 200 100] /Resources << /XObject << {names} >> >> /Filter /FlateDecode"),
                &zlib(&format!("/F{next} Do ").repeat(1000).into_bytes()),
            );
        }
    })
}

const REFUSED: &str = "pdf page asks for more work than the interpreter is given";

fn refused(file: Vec<u8>) -> bool {
    read_page(file, 0, &FontLibrary::new()) == Err(REFUSED)
}

/// The interpreter would draw the forms of this file 10^24 times, and
/// cannot be stopped between two of them: the page is not given to it.
#[test]
fn forms_that_only_draw_forms_are_refused_before_they_are_drawn() {
    assert!(refused(form_bomb()));
    // The same forms drawn once each are a page like any other.
    let vectors = with(
        b"/F0 Do 0 0 m 5 5 l S",
        "/XObject << /F0 5 0 R >>",
        |writer| {
            writer.stream(
                "/Subtype /Form /BBox [0 0 200 100] /Resources << /XObject << /F1 6 0 R >> >>",
                b"/F1 Do 0 0 m 1 1 l S",
            );
            writer.stream("/Subtype /Form /BBox [0 0 200 100]", b"0 0 m 2 2 l S");
        },
    );
    assert_eq!((vectors.strokes.len(), vectors.truncated), (3, false));
}

/// Work the interpreter does without drawing, so that no device sees it:
/// each is counted by the audit.
#[test]
fn work_that_never_reaches_the_device_is_counted_beforehand() {
    let big = zlib(&b"0 0 m 1 1 l S\n".repeat(200_000));
    let filler = "/Subtype /Form /BBox [0 0 9 9] /Filter /FlateDecode";

    // Sixty forms in each other: the interpreter draws fifty deep, and
    // decodes what a form at that depth names without drawing it.
    let deep = |inner: &[u8]| {
        one_page(
            b"/F0 Do 0 0 m 5 5 l S",
            "/XObject << /F0 5 0 R >>",
            |writer| {
                for index in 0..60 {
                    let next = format!("/F{} Do", index + 1).into_bytes();
                    writer.stream(
                    &format!("/Subtype /Form /BBox [0 0 9 9] /Resources << /XObject << /F{} {} 0 R /B 66 0 R >> >>", index + 1, index + 6),
                    if index == 49 { inner } else { &next },
                );
                }
                // Object 65 ends the chain, 66 is the large form.
                writer.stream("/Subtype /Form /BBox [0 0 9 9]", b"");
                writer.stream(filler, &big);
            },
        )
    };
    assert!(refused(deep(&b"/B Do ".repeat(200))));
    let vectors = read(deep(b"/B Do"));
    assert_eq!(
        (vectors.strokes.len(), vectors.truncated),
        (1, false),
        "the large form lies too deep to be drawn"
    );

    // Forms under optional content that is hidden are decoded all the same.
    let mut writer = PdfWriter::new();
    writer.object(b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] >> >> >>");
    writer.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    writer.object(
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R \
          /Resources << /Properties << /Off 6 0 R >> /XObject << /F 5 0 R >> >> >>",
    );
    let mut hidden = b"/OC /Off BDC ".to_vec();
    hidden.extend(b"/F Do ".repeat(200));
    hidden.extend_from_slice(b"EMC");
    writer.stream("", &hidden);
    writer.stream(filler, &big);
    writer.object(b"<< /Type /OCG /Name (hidden) >>");
    assert!(refused(writer.finish()));

    // The group of a soft mask is decoded each time the state is set.
    let masked = one_page(
        &b"/GS gs ".repeat(200),
        "/ExtGState << /GS << /SMask << /S /Alpha /G 5 0 R >> >> >>",
        |writer| {
            writer.stream(&format!("{filler} /Group << /S /Transparency >>"), &big);
        },
    );
    assert!(refused(masked));
    let masked = one_page(
        b"/GS gs 0 0 5 5 re f",
        "/ExtGState << /GS << /SMask << /S /Alpha /G 5 0 R >> >> >>",
        |writer| {
            writer.stream(
                &format!("{filler} /Group << /S /Transparency >>"),
                b"0 0 5 5 re f",
            );
        },
    );
    let vectors = read(masked);
    assert_eq!((vectors.fills.len(), vectors.approximations), (1, 1));

    // The procedure of a Type 3 glyph, for each glyph shown.
    let glyphs = format!("BT /T3 10 Tf ({}) Tj ET", "A".repeat(200));
    let type3 = one_page(glyphs.as_bytes(), "/Font << /T3 5 0 R >>", |writer| {
        writer.object(
            b"<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] \
              /CharProcs << /sq 6 0 R >> /Encoding << /Type /Encoding /Differences [65 /sq] >> \
              /FirstChar 65 /LastChar 65 /Widths [1000] >>",
        );
        writer.stream("/Filter /FlateDecode", &big);
    });
    assert!(refused(type3));

    // The cell of a tiling pattern, each time it is set.
    let tiled = one_page(
        &b"/Pattern cs /P scn ".repeat(200),
        "/Pattern << /P 5 0 R >>",
        |writer| {
            writer.stream(
            "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 /Resources << >> /Filter /FlateDecode",
            &big,
        );
        },
    );
    assert!(refused(tiled));
}

/// What the device is asked is counted too: the page ends at the count,
/// with what was drawn until then.
#[test]
fn the_device_ends_the_page_at_its_call_budget() {
    let mut collector = Collector::new();
    collector.calls = MAX_OPERATORS - 1;
    collector.tick();
    assert!(!collector.out.truncated);
    let ended = catch_unwind(AssertUnwindSafe(|| collector.tick())).unwrap_err();
    assert!(is_stop(ended.as_ref()));
    assert!(collector.out.truncated);
}

#[test]
fn points_past_the_budget_end_the_page() {
    // A million and a half lines of two points.
    let mut content = Vec::new();
    for _ in 0..1_500_000 {
        content.extend_from_slice(b"0 0 m 9 9 l S\n");
    }
    let vectors = read(one_page(&content, "", |_| {}));
    assert!(vectors.truncated);
    assert_eq!(vectors.strokes.len(), MAX_POINTS / 2);

    // Text counts by its triangles.
    let mut content = b"BT /F1 10 Tf ".to_vec();
    for _ in 0..40_000 {
        content.extend_from_slice(b"1 0 0 1 0 0 Tm (mmmmmmmmmmmmmmmm) Tj\n");
    }
    let vectors = read(one_page(&content, HELVETICA, |_| {}));
    assert!(vectors.truncated);
    let points: usize = vectors.fills.iter().map(|fill| fill.triangles.len()).sum();
    assert!(
        points <= MAX_POINTS && points > MAX_POINTS - 1000,
        "{points}"
    );
}

#[test]
fn pictures_are_counted_by_their_placements_and_a_huge_one_is_not_decoded() {
    let side = 2048usize;
    let vectors = with(&b"/I Do ".repeat(40), "/XObject << /I 5 0 R >>", |writer| {
        writer.stream(
            &format!("/Subtype /Image /Width {side} /Height {side} /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /FlateDecode"),
            &zlib(&vec![7u8; side * side]),
        );
    });
    assert_eq!(vectors.images.len(), 16);
    assert!(vectors.truncated);
    assert_eq!(vectors.unsupported_images, 24);
    assert!(vectors
        .images
        .iter()
        .all(|image| Arc::ptr_eq(&image.picture, &vectors.images[0].picture)));

    // 65536 squared by its dictionary, a few bytes of data.
    let vectors = with(
        b"/I Do 0 0 m 9 9 l S",
        "/XObject << /I 5 0 R >>",
        |writer| {
            writer.stream("/Subtype /Image /Width 65536 /Height 65536 /BitsPerComponent 8 /ColorSpace /DeviceGray", &[0; 16]);
        },
    );
    assert_eq!(
        (
            vectors.images.len(),
            vectors.unsupported_images,
            vectors.strokes.len()
        ),
        (0, 1, 1)
    );
}

#[test]
fn clips_nested_without_end_and_dashes_without_length_end() {
    // Ten thousand rectangles in each other stay one level deep.
    let mut content = b"q 0 0 100 100 re W n\n".repeat(10_000);
    content.extend(b"0 0 m 50 50 l S\n".repeat(1000));
    let vectors = read(one_page(&content, "", |_| {}));
    assert_eq!(vectors.strokes.len(), 1000);
    assert!(!vectors.truncated);

    // A pattern of a millionth of a unit over a long line is drawn solid.
    let vectors = page(b"[0.000001] 0 d 0 0 m 100 0 l S");
    assert_eq!((vectors.strokes.len(), vectors.approximations), (1, 1));
}

#[test]
fn a_file_or_a_page_that_does_not_open_is_an_error() {
    let fonts = FontLibrary::new();
    assert_eq!(
        read_page(b"not a pdf".to_vec(), 0, &fonts).unwrap_err(),
        "pdf file could not be read"
    );
    assert_eq!(
        read_page(Vec::new(), 0, &fonts).unwrap_err(),
        "pdf file could not be read"
    );
    assert_eq!(
        read_page(one_page(b"", "", |_| {}), 3, &fonts).unwrap_err(),
        "pdf page was not found"
    );
}

#[test]
fn the_built_in_page_stands_where_the_interpreter_is_not_to_be_used() {
    let fonts = FontLibrary::new();
    let built_in = |file: &[u8]| crate::render::pdf_page::read_page(file, 0);
    // A page with text: the interpreter's, with the text.
    let file = one_page(b"BT /F1 20 Tf (Hi) Tj ET 0 0 m 9 9 l S", HELVETICA, |_| {});
    let improved = improve(built_in(&file), file, 0, &fonts);
    let page = improved.page.unwrap();
    assert_eq!(
        (page.fills.len(), page.text_runs, improved.note),
        (2, 0, None)
    );

    // A page the built-in reader ended at a limit never reaches it.
    let bomb = form_bomb();
    let read = built_in(&bomb);
    assert!(read.as_ref().unwrap().truncated);
    let improved = improve(read.clone(), bomb, 0, &fonts);
    assert_eq!((improved.page, improved.note), (read, None));

    // A page that only the interpreter ends at a limit: the paths of the
    // built-in reader, whole, and the reason.
    let mut content = b"0 0 m 9 9 l S BT /F1 10 Tf ".to_vec();
    for _ in 0..40_000 {
        content.extend_from_slice(b"1 0 0 1 0 0 Tm (mmmmmmmmmmmmmmmm) Tj\n");
    }
    content.extend_from_slice(b"ET 0 0 m 5 5 l S");
    let file = one_page(&content, HELVETICA, |_| {});
    let improved = improve(built_in(&file), file, 0, &fonts);
    let page = improved.page.unwrap();
    assert_eq!(
        (page.strokes.len(), page.fills.len(), page.truncated),
        (2, 0, false)
    );
    assert_eq!(
        improved.note,
        Some("pdf page ran into the limits of the interpreter")
    );

    // A file neither reads keeps the reason of the built-in reader.
    let improved = improve(built_in(b"junk"), b"junk".to_vec(), 0, &fonts);
    assert_eq!(improved.page, built_in(b"junk"));
    assert_eq!(improved.note, None);
}
