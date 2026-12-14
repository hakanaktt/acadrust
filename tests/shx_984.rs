//! Compiled SHX reader (#984). Every file here is built by the encoder below from the
//! published description of the format; no Autodesk font is used or shipped.
use acadrust::shx::{ShxErrorReason as R, ShxFont, ShxKind, MAX_FILE_BYTES};
use std::f64::consts::{FRAC_PI_2, PI};

const SHAPES10: &[u8] = b"AutoCAD-86 shapes 1.0\r\n\x1a";
const SHAPES11: &[u8] = b"AutoCAD-86 shapes 1.1\r\n\x1a";
const UNIFONT: &[u8] = b"AutoCAD-86 unifont 1.0\r\n\x1a";
const BIGFONT: &[u8] = b"AutoCAD-86 bigfont 1.0\r\n\x1a";

fn named(name: &str, codes: &[u8]) -> Vec<u8> {
    let mut v = name.as_bytes().to_vec();
    v.push(0);
    v.extend_from_slice(codes);
    v
}

fn shapes(sig: &[u8], glyphs: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut v = sig.to_vec();
    let first = glyphs.iter().map(|g| g.0).min().unwrap_or(0);
    let last = glyphs.iter().map(|g| g.0).max().unwrap_or(0);
    for n in [first, last, glyphs.len() as u16] {
        v.extend_from_slice(&n.to_le_bytes());
    }
    for (n, d) in glyphs {
        v.extend_from_slice(&n.to_le_bytes());
        v.extend_from_slice(&(d.len() as u16).to_le_bytes());
    }
    for (_, d) in glyphs {
        v.extend_from_slice(d);
    }
    v
}

fn unifont(info: &[u8], glyphs: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut v = UNIFONT.to_vec();
    v.extend_from_slice(&(glyphs.len() as u32).to_le_bytes());
    v.extend_from_slice(&(info.len() as u16).to_le_bytes());
    v.extend_from_slice(info);
    for (n, d) in glyphs {
        v.extend_from_slice(&n.to_le_bytes());
        v.extend_from_slice(&(d.len() as u16).to_le_bytes());
        v.extend_from_slice(d);
    }
    v
}

fn bigfont(ranges: &[(u8, u8)], glyphs: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut v = BIGFONT.to_vec();
    v.extend_from_slice(&(glyphs.len() as u16).to_le_bytes());
    v.extend_from_slice(&(ranges.len() as u16).to_le_bytes());
    for (a, b) in ranges {
        v.extend_from_slice(&[*a, *b]);
    }
    let mut offset = v.len() + glyphs.len() * 8;
    for (n, d) in glyphs {
        v.extend_from_slice(&n.to_le_bytes());
        v.extend_from_slice(&(d.len() as u16).to_le_bytes());
        v.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += d.len();
    }
    for (_, d) in glyphs {
        v.extend_from_slice(d);
    }
    v
}

/// One glyph in a shapes 1.0 file, parsed and expanded.
fn one(codes: &[u8]) -> acadrust::shx::ShxStrokes {
    let mut d = named("G", codes);
    d.push(0);
    let font = ShxFont::parse(&shapes(SHAPES10, &[(1, d)])).unwrap();
    font.strokes(1, false).unwrap()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

fn point(p: [f64; 2], x: f64, y: f64) {
    close(p[0], x);
    close(p[1], y);
}

#[test]
fn shapes_1_0_and_1_1_headers() {
    let font_info = named("SIMPLEX", &[21, 7, 0, 0]);
    for (sig, kind) in [(SHAPES10, ShxKind::Shapes10), (SHAPES11, ShxKind::Shapes11)] {
        let bytes = shapes(
            sig,
            &[(0, font_info.clone()), (65, named("A", &[0x20, 0x14, 0]))],
        );
        let font = ShxFont::parse(&bytes).unwrap();
        assert_eq!(font.kind, kind);
        let info = font.info.as_ref().unwrap();
        assert_eq!(
            (info.name.as_str(), info.above, info.below, info.modes),
            ("SIMPLEX", 21, 7, 0)
        );
        assert_eq!(info.encoding, None);
        let glyph = font.glyph(65).unwrap();
        assert_eq!(glyph.name, "A");
        assert_eq!(glyph.definition, vec![0x20, 0x14, 0]);
        assert!(font.glyph(66).is_none());
        assert_eq!(font.glyphs().count(), 1);
    }
}

#[test]
fn bad_header_is_typed_error() {
    for bytes in [
        &b""[..],
        b"AutoCAD-86 shapes 2.0\r\n\x1a",
        b"not a font at all.......",
    ] {
        assert_eq!(ShxFont::parse(bytes).unwrap_err().reason, R::BadHeader);
    }
}

#[test]
fn unifont_glyph_strokes() {
    let info = named("UNI", &[18, 4, 2, 1, 0, 0]);
    // 2 right, pen up, 1 up, pen down, 3 left-down diagonal (len 3 dir 10)
    let glyph = named("U+4E00", &[0x20, 2, 0x14, 1, 0x3A, 0]);
    let font = ShxFont::parse(&unifont(&info, &[(0x4E00, glyph)])).unwrap();
    assert_eq!(font.kind, ShxKind::Unifont);
    let i = font.info.as_ref().unwrap();
    assert_eq!(
        (i.name.as_str(), i.above, i.below, i.modes),
        ("UNI", 18, 4, 2)
    );
    assert_eq!((i.encoding, i.embedding), (Some(1), Some(0)));
    let s = font.strokes(0x4E00, false).unwrap();
    assert_eq!(s.strokes.len(), 3);
    assert!(s.strokes[0].pen_down && !s.strokes[1].pen_down && s.strokes[2].pen_down);
    point(s.strokes[0].to, 2.0, 0.0);
    point(s.strokes[1].to, 2.0, 1.0);
    point(s.strokes[2].to, -1.0, -2.0);
    point(s.end, -1.0, -2.0);
}

#[test]
fn unifont_subshape_uses_two_byte_number() {
    let info = named("UNI", &[10, 2, 0, 1, 0, 0]);
    let sub = named("sub", &[0x30, 0]);
    let main = named("main", &[7, 0x12, 0x34, 0x14, 0]);
    let font = ShxFont::parse(&unifont(&info, &[(0x1234, sub), (0x2000, main)])).unwrap();
    let s = font.strokes(0x2000, false).unwrap();
    assert_eq!(s.strokes.len(), 2);
    point(s.end, 3.0, 1.0);
}

#[test]
fn bigfont_escape_ranges() {
    let glyph_a = vec![0x20, 0x14, 0];
    let glyph_b = vec![0x40, 0];
    let bytes = bigfont(
        &[(0x81, 0x9F), (0xE0, 0xFC)],
        &[(0x8140, glyph_a), (0xE040, glyph_b)],
    );
    let font = ShxFont::parse(&bytes).unwrap();
    assert_eq!(font.kind, ShxKind::Bigfont);
    assert_eq!(font.escape_ranges, vec![(0x81, 0x9F), (0xE0, 0xFC)]);
    for (b, lead) in [
        (0x80, false),
        (0x81, true),
        (0x9F, true),
        (0xA0, false),
        (0xE0, true),
        (0xFC, true),
        (0xFD, false),
        (0x41, false),
    ] {
        assert_eq!(font.is_lead_byte(b), lead, "{b:#x}");
    }
    assert_eq!(font.glyph(0x8140).unwrap().name, "");
    let s = font.strokes(0xE040, false).unwrap();
    point(s.end, 4.0, 0.0);
}

#[test]
fn bigfont_subshape_one_byte_or_extended_big_endian() {
    let sub = vec![0x20, 0];
    let small = vec![0x40, 0];
    let direct = vec![7, 0x41, 0];
    let placed = vec![7, 0, 0x81, 0x40, 1, 2, 3, 4, 0];
    let bytes = bigfont(
        &[(0x81, 0xFE)],
        &[(0x8140, sub), (0x41, small), (0x8200, direct), (0x8300, placed)],
    );
    let font = ShxFont::parse(&bytes).unwrap();
    point(font.strokes(0x8200, false).unwrap().end, 4.0, 0.0);
    point(font.strokes(0x8300, false).unwrap().end, 2.0, 0.0);
}

#[test]
fn octant_arc_kept_as_arc() {
    // radius 10, start octant 0, two octants counter-clockwise
    let s = one(&[0x0A, 10, 0x02]);
    assert_eq!(s.strokes.len(), 1);
    let arc = s.strokes[0].arc.expect("an arc, not a chord");
    point(arc.center, -10.0, 0.0);
    close(arc.radius, 10.0);
    close(arc.start_angle, 0.0);
    close(arc.sweep, FRAC_PI_2);
    point(s.end, -10.0, 10.0);
    // clockwise full circle from octant 2: sweep -2 pi, ends where it began
    let s = one(&[0x0A, 5, 0xA0]);
    let arc = s.strokes[0].arc.unwrap();
    close(arc.start_angle, FRAC_PI_2);
    close(arc.sweep, -2.0 * PI);
    point(s.end, 0.0, 0.0);
}

#[test]
fn fractional_arc_matches_the_published_example() {
    // 55 to 95 degrees, radius 3: 11, (56, 28, 0, 3, 012) in the published notation
    let s = one(&[0x0B, 56, 28, 0, 3, 0x12]);
    let arc = s.strokes[0].arc.unwrap();
    close(arc.radius, 3.0);
    let deg = |r: f64| r.to_degrees();
    assert!(
        (deg(arc.start_angle) - 55.0).abs() < 0.2,
        "{}",
        deg(arc.start_angle)
    );
    assert!((deg(arc.start_angle + arc.sweep) - 95.0).abs() < 0.2);
    // high radius byte: 1 * 256 + 4
    let s = one(&[0x0B, 0, 0, 1, 4, 0x01]);
    close(s.strokes[0].arc.unwrap().radius, 260.0);
}

#[test]
fn bulge_arc_kept_as_arc() {
    // 10 right with bulge 127 (1.0): a counter-clockwise semicircle
    let s = one(&[0x0C, 10, 0, 127]);
    let arc = s.strokes[0].arc.expect("an arc");
    point(arc.center, 5.0, 0.0);
    close(arc.radius, 5.0);
    close(arc.start_angle.abs(), PI);
    close(arc.sweep, PI);
    point(s.end, 10.0, 0.0);
    // negative bulge goes the other way round, centre unchanged
    let s = one(&[0x0C, 10, 0, 0x81]);
    let arc = s.strokes[0].arc.unwrap();
    point(arc.center, 5.0, 0.0);
    assert!(arc.sweep < 0.0);
    // bulge 0 is a plain line
    assert!(one(&[0x0C, 4, 3, 0]).strokes[0].arc.is_none());
}

#[test]
fn multiple_bulge_arcs_end_at_zero_zero() {
    let s = one(&[0x0D, 4, 0, 127, 0, 4, 64, 0, 0, 0x20]);
    assert_eq!(s.strokes.len(), 3);
    assert!(s.strokes[0].arc.is_some() && s.strokes[1].arc.is_some());
    assert!(s.strokes[2].arc.is_none());
    point(s.end, 6.0, 4.0);
}

#[test]
fn vectors_scale_pen_and_position_stack() {
    // all sixteen directions at length 2 land on the published unit vectors
    let expect = [
        (2.0, 0.0),
        (2.0, 1.0),
        (2.0, 2.0),
        (1.0, 2.0),
        (0.0, 2.0),
        (-1.0, 2.0),
        (-2.0, 2.0),
        (-2.0, 1.0),
        (-2.0, 0.0),
        (-2.0, -1.0),
        (-2.0, -2.0),
        (-1.0, -2.0),
        (0.0, -2.0),
        (1.0, -2.0),
        (2.0, -2.0),
        (2.0, -1.0),
    ];
    for (d, (x, y)) in expect.iter().enumerate() {
        let s = one(&[0x20 | d as u8]);
        point(s.end, *x, *y);
    }
    // scale: multiply by 4 then divide by 2 is x2; 8 displacement signed bytes
    let s = one(&[4, 4, 3, 2, 8, 3, 0xFE]);
    point(s.end, 6.0, -4.0);
    // push, move, pop returns to the pushed point; 9 takes pairs up to (0,0)
    let s = one(&[5, 2, 9, 5, 5, 0xFB, 0, 0, 0, 6]);
    point(s.end, 0.0, 0.0);
    assert!(!s.strokes[0].pen_down);
    assert_eq!(s.strokes.len(), 2);
}

#[test]
fn vertical_only_code_applies_to_vertical_text_only() {
    // 14 followed by an 8 (two operands): kept for vertical text, skipped for horizontal
    let mut d = named("G", &[0x0E, 8, 0, 5, 0x20, 0]);
    d.push(0);
    let font = ShxFont::parse(&shapes(SHAPES10, &[(1, d)])).unwrap();
    point(font.strokes(1, true).unwrap().end, 2.0, 5.0);
    point(font.strokes(1, false).unwrap().end, 2.0, 0.0);
}

#[test]
fn subshape_depth_over_8_refused() {
    // glyph k calls glyph k + 1; the last one draws a line
    let chain = |n: u16| {
        let mut g: Vec<(u16, Vec<u8>)> = (1..n)
            .map(|k| (k, named("c", &[7, (k + 1) as u8, 0])))
            .collect();
        g.push((n, named("end", &[0x20, 0])));
        ShxFont::parse(&shapes(SHAPES10, &g)).unwrap()
    };
    // 8 nested calls are fine, a ninth is not
    point(chain(9).strokes(1, false).unwrap().end, 2.0, 0.0);
    let e = chain(10).strokes(1, false).unwrap_err();
    assert_eq!(e.reason, R::SubshapeDepth);
}

#[test]
fn subshape_missing_and_recursion_are_typed_errors() {
    let font = ShxFont::parse(&shapes(
        SHAPES10,
        &[(1, named("a", &[7, 9, 0])), (2, named("b", &[7, 2, 0]))],
    ))
    .unwrap();
    assert_eq!(
        font.strokes(1, false).unwrap_err().reason,
        R::SubshapeMissing
    );
    assert_eq!(font.strokes(2, false).unwrap_err().reason, R::SubshapeDepth);
    assert_eq!(font.strokes(3, false).unwrap_err().reason, R::NoSuchGlyph);
}

#[test]
fn bad_state_and_bad_codes_are_typed_errors() {
    for (codes, reason) in [
        (vec![3, 0, 0], R::BadState),
        (vec![6, 0], R::BadState),
        (vec![0x0F, 0], R::BadCode),
        (vec![8], R::BadCode),
        (vec![0x0A], R::BadCode),
    ] {
        let mut d = named("G", &codes);
        d.push(0);
        let font = ShxFont::parse(&shapes(SHAPES10, &[(1, d)])).unwrap();
        assert_eq!(
            font.strokes(1, false).unwrap_err().reason,
            reason,
            "{codes:?}"
        );
    }
    let pushes = vec![5; 17];
    let font = ShxFont::parse(&shapes(SHAPES10, &[(1, named("G", &pushes))])).unwrap();
    assert_eq!(font.strokes(1, false).unwrap_err().reason, R::BadState);
}

#[test]
fn stroke_count_is_capped() {
    // 1000 strokes a glyph, called 100 times: 100,000 strokes, over the 65,536 cap
    let body = vec![0x10; 1000];
    let caller = [7, 2].repeat(100);
    let font = ShxFont::parse(&shapes(
        SHAPES10,
        &[(1, named("c", &caller)), (2, named("b", &body))],
    ))
    .unwrap();
    assert_eq!(
        font.strokes(1, false).unwrap_err().reason,
        R::TooManyStrokes
    );
}

#[test]
fn file_over_8_mib_refused() {
    let mut bytes = shapes(SHAPES10, &[(1, named("a", &[0x10, 0]))]);
    bytes.resize(MAX_FILE_BYTES + 1, 0);
    assert_eq!(ShxFont::parse(&bytes).unwrap_err().reason, R::FileTooLarge);
    bytes.truncate(MAX_FILE_BYTES);
    ShxFont::parse(&bytes).unwrap();
}

#[test]
fn glyph_codes_over_4096_refused() {
    let mut ok = vec![0x10; 4096];
    let font = ShxFont::parse(&shapes(SHAPES10, &[(1, ok.clone())]));
    // no name terminator: refused on the name first, so give it one
    assert_eq!(font.unwrap_err().reason, R::BadGlyphName);
    ok[0] = 0;
    ok.resize(4097, 0x10);
    ShxFont::parse(&shapes(SHAPES10, &[(1, ok.clone())])).unwrap();
    ok.push(0x10);
    assert_eq!(
        ShxFont::parse(&shapes(SHAPES10, &[(1, ok.clone())]))
            .unwrap_err()
            .reason,
        R::GlyphTooLong
    );
    let big = bigfont(&[(0x81, 0xFE)], &[(0x8140, vec![0x10; 4097])]);
    assert_eq!(ShxFont::parse(&big).unwrap_err().reason, R::GlyphTooLong);
}

#[test]
fn glyph_count_over_65536_refused() {
    let mut v = UNIFONT.to_vec();
    v.extend_from_slice(&70_000u32.to_le_bytes());
    v.extend_from_slice(&[0, 0]);
    assert_eq!(ShxFont::parse(&v).unwrap_err().reason, R::TooManyGlyphs);
}

#[test]
fn truncated_file_is_typed_error() {
    let files = [
        shapes(
            SHAPES11,
            &[
                (0, named("F", &[9, 2, 0])),
                (65, named("A", &[0x20, 0x14, 0])),
            ],
        ),
        unifont(
            &named("U", &[9, 2, 0, 1, 0, 0]),
            &[(65, named("A", &[0x20, 0]))],
        ),
        bigfont(&[(0x81, 0xFE)], &[(0x8140, vec![0x20, 0])]),
    ];
    for full in files {
        ShxFont::parse(&full).unwrap();
        let mut typed = 0;
        for cut in 0..full.len() - 1 {
            // every prefix either parses (the tail was optional) or fails with a typed error; never panics
            if let Err(e) = ShxFont::parse(&full[..cut]) {
                assert!(
                    matches!(e.reason, R::Truncated | R::BadHeader | R::BadGlyphName),
                    "{e}"
                );
                typed += 1;
            }
        }
        assert!(typed > full.len() / 2, "{typed} of {}", full.len());
        // the last byte of a table-driven file is the end of a glyph: cutting it is refused
        assert_eq!(
            ShxFont::parse(&full[..full.len() - 1])
                .map(|_| ())
                .err()
                .map(|e| e.reason)
                .unwrap_or(R::Truncated),
            R::Truncated
        );
    }
}

#[test]
#[expect(clippy::let_underscore_must_use, reason = "only a panic fails this test")]
fn mutated_files_never_panic() {
    // the deterministic stand-in for a fuzz corpus: flip every byte of three valid files
    let files = [
        shapes(
            SHAPES10,
            &[
                (0, named("F", &[9, 2, 0])),
                (
                    65,
                    named("A", &[0x20, 7, 66, 0x0A, 5, 0x12, 0x0C, 4, 4, 100, 0]),
                ),
                (66, named("B", &[0x14, 0])),
            ],
        ),
        unifont(
            &named("U", &[9, 2, 0, 1, 0, 0]),
            &[
                (65, named("A", &[0x20, 7, 0, 66, 0x0D, 2, 2, 50, 0, 0, 0])),
                (66, named("B", &[0x14, 0])),
            ],
        ),
        bigfont(
            &[(0x81, 0xFE)],
            &[
                (0x8140, vec![0x20, 7, 0, 0x81, 0x41, 0, 0, 1, 1, 0]),
                (0x8141, vec![0x0B, 1, 2, 0, 9, 0x93, 0]),
            ],
        ),
    ];
    for full in &files {
        for at in 0..full.len() {
            for flip in [0x00u8, 0x01, 0x7F, 0x80, 0xFF] {
                let mut bytes = full.clone();
                bytes[at] ^= flip;
                if let Ok(font) = ShxFont::parse(&bytes) {
                    let codes: Vec<u32> = font.glyphs().map(|g| g.code).collect();
                    for code in codes {
                        let _: Result<_, _> = font.strokes(code, false);
                        let _: Result<_, _> = font.strokes(code, true);
                    }
                }
            }
        }
    }
}

/// Set ACADRUST_SHX_SAMPLE to a compiled file to run it through the reader; without it this does
/// nothing, so a green run proves the real file only when the variable was set (the log says).
#[test]
fn real_file_from_environment_if_given() {
    let Ok(path) = std::env::var("ACADRUST_SHX_SAMPLE") else {
        eprintln!("ACADRUST_SHX_SAMPLE not set: no real file checked");
        return;
    };
    let font = ShxFont::parse(&std::fs::read(path).unwrap()).unwrap();
    assert!(font.glyphs().count() > 0);
    for g in font.glyphs() {
        let s = font.strokes(g.code, false).unwrap();
        eprintln!(
            "glyph {} {:?}: {} strokes, ends {:?}",
            g.code,
            g.name,
            s.strokes.len(),
            s.end
        );
        assert!(!s.strokes.is_empty());
    }
}

#[test]
fn zero_chord_bulge_is_a_plain_step() {
    let s = one(&[0x0C, 0, 0, 100]);
    assert!(s.strokes.iter().all(|k| k.arc.is_none() && k.to.iter().all(|v| v.is_finite())));
}
