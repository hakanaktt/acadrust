//! Compiled SHX reader (#984). Every file here is built by the encoders below from the
//! description of the format (`cadsmith/shxio`, `docs/shx.md`); no real font is used or shipped.
//! The expected strokes of the edge cases are the ones that project measured in AutoCAD.
use acadrust::shx::{
    ShxErrorReason as R, ShxFace, ShxFaceGlyph, ShxFont, ShxKind, ShxRun, ShxStrokes,
    MAX_FILE_BYTES, MAX_STEPS, MAX_STROKES,
};
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

const SHAPES10: &[u8] = b"AutoCAD-86 shapes 1.0\r\n\x1a";
const SHAPES11: &[u8] = b"AutoCAD-86 shapes 1.1\r\n\x1a";
const UNIFONT: &[u8] = b"AutoCAD-86 unifont 1.0\r\n\x1a";
const BIGFONT: &[u8] = b"AutoCAD-86 bigfont 1.0\r\n\x1a";

/// A record: a name, its terminator and the codes.
fn named(name: &str, codes: &[u8]) -> Vec<u8> {
    let mut v = name.as_bytes().to_vec();
    v.push(0);
    v.extend_from_slice(codes);
    v
}

/// A shapes file of records in the order given: two hints, the count, the index, the records.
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

/// A unifont: the count of its records, shape 0 included, then a number, a length and a record
/// each. `info` is shape 0's record.
fn unifont(info: &[u8], glyphs: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut v = UNIFONT.to_vec();
    v.extend_from_slice(&(glyphs.len() as u16 + 1).to_le_bytes());
    let header = (0, info.to_vec());
    for (n, d) in std::iter::once(&header).chain(glyphs) {
        v.extend_from_slice(&n.to_le_bytes());
        v.extend_from_slice(&(d.len() as u16).to_le_bytes());
        v.extend_from_slice(d);
    }
    v
}

fn prime_from(from: usize) -> usize {
    (from..)
        .find(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0))
        .unwrap()
}

/// A bigfont as AutoCAD's compiler writes one: a leading 8, the slot count, the range count, the
/// ranges of two 16-bit numbers each, then an open addressing hash table of 8-byte slots (number,
/// length, offset; unused ones all zero) and the records in source order. `head` is shape 0's
/// record.
fn bigfont(head: &[u8], ranges: &[(u16, u16)], glyphs: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut records = vec![(0u16, head.to_vec())];
    records.extend(glyphs.iter().cloned());
    let slots = prime_from((records.len() * 7).div_ceil(5).max(7));
    let mut table: Vec<Option<usize>> = vec![None; slots];
    for (at, (code, _)) in records.iter().enumerate() {
        let code = *code as usize;
        let mut slot = ((code & 0xFF) << 8 | code >> 8) % slots;
        while table[slot].is_some() {
            slot = (slot + 1) % slots;
        }
        table[slot] = Some(at);
    }
    let mut v = BIGFONT.to_vec();
    for n in [8, slots as u16, ranges.len() as u16] {
        v.extend_from_slice(&n.to_le_bytes());
    }
    for (low, high) in ranges {
        v.extend_from_slice(&low.to_le_bytes());
        v.extend_from_slice(&high.to_le_bytes());
    }
    let mut starts = Vec::new();
    let mut offset = v.len() + slots * 8;
    for (_, d) in &records {
        starts.push(offset);
        offset += d.len();
    }
    for slot in table {
        let (code, length, start) = slot.map_or((0, 0, 0), |at| {
            (records[at].0, records[at].1.len(), starts[at])
        });
        v.extend_from_slice(&code.to_le_bytes());
        v.extend_from_slice(&(length as u16).to_le_bytes());
        v.extend_from_slice(&(start as u32).to_le_bytes());
    }
    for (_, d) in &records {
        v.extend_from_slice(d);
    }
    v
}

/// Unnamed records of programs, each ended by its end code.
fn programs(list: &[(u16, &[u8])]) -> Vec<(u16, Vec<u8>)> {
    list.iter()
        .map(|(code, program)| {
            let mut record = named("", program);
            record.push(0);
            (*code, record)
        })
        .collect()
}

/// A mark that shows where a string stands: up 2, right 1, down 2, then right 1 with the pen up.
const MARK: &[u8] = &[1, 0x24, 0x10, 0x2C, 2, 0x10];

/// A sound shapes file: a header of `above` and 2 below, the mark as `M` and these programs.
fn shapes_font(above: u8, list: &[(u16, &[u8])]) -> ShxFont {
    let mut records = vec![(0, named("made", &[above, 2, 0, 0]))];
    records.extend(programs(list));
    if !list.iter().any(|(code, _)| *code == u16::from(b'M')) {
        records.extend(programs(&[(u16::from(b'M'), MARK)]));
    }
    records.sort_by_key(|record| record.0);
    let mut file = shapes(SHAPES10, &records);
    file.extend_from_slice(b"EOF");
    ShxFont::parse(&file).unwrap()
}

/// A sound unifont of 10 above and 2 below, the mark as `M` and these programs.
fn unifont_font(list: &[(u16, &[u8])]) -> ShxFont {
    let mut records = programs(list);
    records.extend(programs(&[(u16::from(b'M'), MARK)]));
    records.sort_by_key(|record| record.0);
    ShxFont::parse(&unifont(&named("made", &[10, 2, 0, 0, 0, 0]), &records)).unwrap()
}

/// A bigfont whose header bytes are `head`, leading with `lead`.
fn big_font(head: &[u8], lead: u16, list: &[(u16, &[u8])]) -> ShxFont {
    ShxFont::parse(&bigfont(
        &named("made", head),
        &[(lead, lead)],
        &programs(list),
    ))
    .unwrap()
}

fn singles<'a>(face: &'a ShxFace, text: &str) -> Vec<Option<ShxFaceGlyph<'a>>> {
    text.bytes()
        .map(|byte| face.single(u32::from(byte)))
        .collect()
}

/// A string of single bytes in a shapes file of 10 above.
fn drawn_in(list: &[(u16, &[u8])], text: &str) -> ShxRun {
    let face = ShxFace::new(shapes_font(10, list), None);
    face.run(&singles(&face, text), false)
}

/// The same in a unifont.
fn drawn_in_unifont(list: &[(u16, &[u8])], text: &str) -> ShxRun {
    let face = ShxFace::new(unifont_font(list), None);
    face.run(&singles(&face, text), false)
}

/// The polylines the pen drew: a new one wherever it came down away from where it last drew.
fn lines(run: &ShxRun) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut last = None;
    for stroke in run.glyphs.iter().flat_map(|glyph| &glyph.strokes) {
        if !stroke.pen_down {
            last = None;
            continue;
        }
        if last != Some(stroke.from) {
            out.push(vec![stroke.from]);
        }
        out.last_mut().unwrap().push(stroke.to);
        last = Some(stroke.to);
    }
    out
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

fn point(p: [f64; 2], x: f64, y: f64) {
    assert!(
        (p[0] - x).abs() < 1e-9 && (p[1] - y).abs() < 1e-9,
        "{p:?} != ({x}, {y})"
    );
}

fn same(found: &[Vec<[f64; 2]>], wanted: &[&[(f64, f64)]]) {
    assert_eq!(found.len(), wanted.len(), "{found:?}");
    for (line, want) in found.iter().zip(wanted) {
        assert_eq!(line.len(), want.len(), "{found:?}");
        for (p, (x, y)) in line.iter().zip(*want) {
            point(*p, *x, *y);
        }
    }
}

fn reason(error: &Option<acadrust::shx::ShxError>) -> Option<R> {
    error.as_ref().map(|error| error.reason)
}

/// One glyph in a shapes 1.0 file without a header, parsed and expanded with a fresh pen.
fn one(codes: &[u8]) -> ShxStrokes {
    let mut d = named("G", codes);
    d.push(0);
    let font = ShxFont::parse(&shapes(SHAPES10, &[(1, d)])).unwrap();
    font.strokes(1, false).unwrap()
}

const A: u16 = b'a' as u16;
const B: u16 = b'b' as u16;

#[test]
fn shapes_1_0_and_1_1_headers() {
    let font_info = named("SIMPLEX", &[21, 7, 0, 0]);
    for (sig, kind, version) in [
        (SHAPES10, ShxKind::Shapes10, (1, 0)),
        (SHAPES11, ShxKind::Shapes11, (1, 1)),
    ] {
        let bytes = shapes(
            sig,
            &[(0, font_info.clone()), (65, named("A", &[0x20, 0x14, 0]))],
        );
        let font = ShxFont::parse(&bytes).unwrap();
        assert_eq!((font.kind(), font.version()), (kind, version));
        let info = font.info().unwrap();
        assert_eq!(
            (info.name.as_str(), info.above, info.below, info.modes),
            ("SIMPLEX", 21, 7, 0)
        );
        assert_eq!((info.encoding, info.width), (None, None));
        close(font.above(), 21.0);
        close(font.below(), 7.0);
        let glyph = font.glyph(65).unwrap();
        assert_eq!(glyph.name, b"A");
        assert_eq!(glyph.name_lossy(), "A");
        assert_eq!(glyph.definition, [0x20, 0x14, 0]);
        assert!(font.glyph(66).is_none());
        // shape 0 is the header, not a glyph
        assert!(font.glyph(0).is_none());
        assert_eq!(font.glyphs().count(), 1);
        assert_eq!(font.cut_records(), 0);
    }
}

#[test]
fn shapes_file_quirks_of_real_files() {
    // the EOF trailer, a number above 255 against a last hint of 255, and a number given twice:
    // the first in the file is kept
    let mut bytes = shapes(
        SHAPES10,
        &[
            (65, named("", &[0x20, 0])),
            (300, named("WIDE", &[0x30, 0])),
            (65, named("", &[0x40, 0])),
        ],
    );
    bytes[26..28].copy_from_slice(&255u16.to_le_bytes());
    bytes.extend_from_slice(b"EOF");
    let font = ShxFont::parse(&bytes).unwrap();
    assert_eq!(font.glyphs().map(|g| g.code).collect::<Vec<_>>(), [65, 300]);
    point(font.strokes(65, false).unwrap().end, 2.0, 0.0);
    point(font.strokes(300, false).unwrap().end, 3.0, 0.0);
    assert_eq!(font.glyph_named("wide").unwrap().code, 300);
    assert!(font.glyph_named("").is_none());
    // a file of shapes has no shape 0: no description, and the height AutoCAD takes is 8
    assert!(font.info().is_none());
    close(font.above(), 8.0);
    // so it is for a header that gives a height of 0
    let zero = ShxFont::parse(&shapes(SHAPES10, &[(0, named("Z", &[0, 64, 2, 0]))])).unwrap();
    assert_eq!(zero.info().unwrap().above, 0);
    close(zero.above(), 8.0);
    close(zero.below(), 64.0);
}

#[test]
fn bad_header_is_typed_error() {
    for bytes in [
        &b""[..],
        b"AutoCAD-86 shapes 2.0\r\n\x1a",
        b"AutoCAD-86 shapes 1.0\r\n",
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
    assert_eq!((font.kind(), font.version()), (ShxKind::Unifont, (1, 0)));
    let i = font.info().unwrap();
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
    point(s.start, 0.0, 0.0);
    point(s.end, -1.0, -2.0);
    assert_eq!((s.stopped, s.forgiven), (None, None));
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
fn unifont_count_is_a_hint() {
    let info = named("U", &[9, 2, 0, 0, 0, 0]);
    let glyphs = programs(&[(65, &[0x20]), (66, &[0x30])]);
    let full = unifont(&info, &glyphs);
    // one record fewer declared than the file holds: the records run to the end of the data
    let mut fewer = full.clone();
    fewer[25..27].copy_from_slice(&2u16.to_le_bytes());
    let font = ShxFont::parse(&fewer).unwrap();
    assert_eq!((font.glyphs().count(), font.cut_records()), (2, 0));
    // a vendor's text after the last record is not a record: its length runs past the end
    let mut signed = full.clone();
    signed.extend_from_slice(b"Vendor Systems, a note after the font");
    let font = ShxFont::parse(&signed).unwrap();
    assert_eq!((font.glyphs().count(), font.cut_records()), (2, 0));
    point(font.strokes(66, false).unwrap().end, 3.0, 0.0);
    // a declared record cut short is kept as far as it goes and reads as zeros past the end
    let cut = &full[..full.len() - 2];
    let font = ShxFont::parse(cut).unwrap();
    assert_eq!((font.glyphs().count(), font.cut_records()), (2, 1));
    let s = font.strokes(66, false).unwrap();
    point(s.end, 0.0, 0.0);
    assert_eq!(reason(&s.forgiven), Some(R::BadCode));
    // a record the count declares and the file does not hold at all is counted too
    let font = ShxFont::parse(&full[..full.len() - 7]).unwrap();
    assert_eq!((font.glyphs().count(), font.cut_records()), (1, 1));
    // unifont 1.1 has the same layout
    let mut later = full;
    later[21] = b'1';
    assert_eq!(ShxFont::parse(&later).unwrap().version(), (1, 1));
}

#[test]
fn bigfont_layout_as_real_files_have_it() {
    let glyph_a = named("FIRST", &[0x20, 0x14, 0]);
    let glyph_b = named("", &[0x40, 0]);
    let bytes = bigfont(
        &named("Big one", &[20, 4, 2, 0]),
        &[(0x81, 0x9F), (0xE0, 0xFC)],
        &[
            (0x8140, glyph_a),
            (0xE040, glyph_b),
            (0x41, named("", &[0x10, 0])),
        ],
    );
    // the table is a hash table: 4 records in 7 slots, the unused ones all zero
    assert_eq!(u16::from_le_bytes([bytes[27], bytes[28]]), 7);
    let font = ShxFont::parse(&bytes).unwrap();
    assert_eq!((font.kind(), font.version()), (ShxKind::Bigfont, (1, 0)));
    assert_eq!(font.escape_ranges(), [(0x81, 0x9F), (0xE0, 0xFC)]);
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
    // shape 0 is the header here too: a name, then above, below and modes
    let info = font.info().unwrap();
    assert_eq!(
        (
            info.name.as_str(),
            info.above,
            info.below,
            info.modes,
            info.width
        ),
        ("Big one", 20, 4, 2, None)
    );
    close(font.width(), 20.0);
    assert_eq!(
        font.glyphs().map(|g| g.code).collect::<Vec<_>>(),
        [0x41, 0x8140, 0xE040]
    );
    // records have names like those of the other kinds
    let glyph = font.glyph(0x8140).unwrap();
    assert_eq!(
        (glyph.name, glyph.definition),
        (&b"FIRST"[..], &[0x20, 0x14, 0][..])
    );
    assert_eq!(font.glyph_named("first").unwrap().code, 0x8140);
    point(font.strokes(0xE040, false).unwrap().end, 4.0, 0.0);
    point(font.strokes(0x8140, false).unwrap().end, 2.0, 1.0);

    // an extended big font gives height, 0, modes, width; the leading field may be 0; 1.1 reads alike
    let mut extended = bigfont(&named("Ext", &[15, 0, 2, 14, 0]), &[(0x81, 0x9F)], &[]);
    extended[21] = b'1';
    extended[25] = 0;
    let font = ShxFont::parse(&extended).unwrap();
    assert_eq!(font.version(), (1, 1));
    assert_eq!(font.info().unwrap().width, Some(14));
    close(font.above(), 15.0);
    close(font.width(), 14.0);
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
    assert_eq!(s.end, [0.0, 0.0]);
    // the pen stands on the circle at the starting octant
    let s = one(&[0x0A, 3, 0x12]);
    point(s.end, -3.0 * 2.0_f64.sqrt(), 0.0);
    // no radius draws nothing and the glyph goes on
    let s = one(&[0x0A, 0, 0x12, 0x20]);
    assert_eq!(s.strokes.len(), 1);
    point(s.end, 2.0, 0.0);
    // a shapes file reads the count from the low nibble: an 8 there takes no octant, a 9 one
    let s = one(&[0x0A, 3, 0x18, 0x20]);
    assert_eq!(s.strokes.len(), 1);
    point(
        one(&[0x0A, 3, 0x19]).end,
        -2.12132034355964,
        0.87867965644036,
    );
    // a unifont reads the low three bits: 0x18 is a whole turn
    let font = unifont_font(&[(A, &[0x0A, 3, 0x18])]);
    let s = font.strokes(u32::from(A), false).unwrap();
    close(s.strokes[0].arc.unwrap().sweep, 2.0 * PI);
}

#[test]
fn fractional_arc_matches_the_published_example() {
    // 55 to 95 degrees, radius 3: 11, (56, 28, 0, 3, 012) in the published notation
    let s = one(&[0x0B, 56, 28, 0, 3, 0x12]);
    let arc = s.strokes[0].arc.unwrap();
    close(arc.radius, 3.0);
    close(arc.start_angle.to_degrees(), 55.0);
    close(arc.sweep.to_degrees(), 40.0);
    assert!((s.end[0] + 1.98220).abs() < 1e-5 && (s.end[1] - 0.53112).abs() < 1e-5);
    // clockwise the offsets run the other way: from 45 - 10 to 0 - 5 degrees
    let s = one(&[0x0B, 56, 28, 0, 3, 0x92]);
    let arc = s.strokes[0].arc.unwrap();
    close(arc.start_angle.to_degrees(), 35.0);
    close(arc.sweep.to_degrees(), -40.0);
    point(
        arc.center,
        -3.0 * 35.0_f64.to_radians().cos(),
        -3.0 * 35.0_f64.to_radians().sin(),
    );
    // an end offset of 0 is the far boundary of the last octant
    let s = one(&[0x0B, 0, 0, 0, 3, 0x12]);
    close(s.strokes[0].arc.unwrap().sweep, FRAC_PI_2);
    point(s.end, -3.0 * 2.0_f64.sqrt(), 0.0);
    // a count of 0 is eight octants: a whole turn
    let s = one(&[0x0B, 0, 0, 0, 3, 0x10]);
    close(s.strokes[0].arc.unwrap().sweep, 2.0 * PI);
    assert_eq!(s.end, [0.0, 0.0]);
    // an end behind the start goes the long way round, either way: 68 on to 56, 22 back to 34
    let s = one(&[0x0B, 128, 64, 0, 3, 0x11]);
    let arc = s.strokes[0].arc.unwrap();
    close(arc.start_angle.to_degrees(), 68.0);
    close(arc.sweep.to_degrees(), 348.0);
    let s = one(&[0x0B, 128, 64, 0, 3, 0x91]);
    let arc = s.strokes[0].arc.unwrap();
    close(arc.start_angle.to_degrees(), 22.0);
    close(arc.sweep.to_degrees(), -348.0);
    // high radius byte: 1 * 256 + 4
    let s = one(&[0x0B, 0, 0, 1, 4, 0x01]);
    close(s.strokes[0].arc.unwrap().radius, 260.0);
    // a unifont runs code 11 as a shapes file does
    for program in [
        &[0x0B, 56, 28, 0, 3, 0x12][..],
        &[0x0B, 128, 64, 0, 3, 0x11],
    ] {
        let font = unifont_font(&[(A, program)]);
        let filed = one(program);
        point(
            font.strokes(u32::from(A), false).unwrap().end,
            filed.end[0],
            filed.end[1],
        );
    }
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
    // the bulge is over 127, so -128 goes past a half turn
    let s = one(&[0x0C, 4, 0, 0x80]);
    close(
        s.strokes[0].arc.unwrap().sweep,
        4.0 * (-128.0_f64 / 127.0).atan(),
    );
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
    // the closing 0,0 has no bulge
    point(one(&[0x0D, 0, 0, 0x20]).end, 2.0, 0.0);
}

#[test]
fn zero_chord_bulge_is_a_plain_step() {
    let s = one(&[0x0C, 0, 0, 100]);
    assert!(s
        .strokes
        .iter()
        .all(|k| k.arc.is_none() && k.to.iter().all(|v| v.is_finite())));
    // with no chord a shapes file reads no bulge: the 50 is a vector, 3 long up and right
    point(one(&[0x0C, 0, 0, 50, 0x20]).end, 5.0, 3.0);
    // a unifont reads it all the same
    point(
        drawn_in_unifont(&[(A, &[0x0C, 0, 0, 50, 0x20])], "a").end,
        2.0,
        0.0,
    );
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
    // a pop draws nothing: the next stroke starts where it left the pen
    let run = drawn_in(&[(A, &[5, 0x40, 6, 0x20])], "a");
    same(
        &lines(&run),
        &[&[(0.0, 0.0), (4.0, 0.0)], &[(0.0, 0.0), (2.0, 0.0)]],
    );
    // four positions are held
    point(
        drawn_in(&[(A, &[5, 5, 5, 5, 0x10, 6, 6, 6, 6, 0x10])], "a").end,
        1.0,
        0.0,
    );
}

#[test]
fn one_pen_draws_a_string() {
    // a scale left at a glyph's end holds for the next
    let run = drawn_in(&[(A, &[3, 2, 0x40])], "aM");
    same(
        &lines(&run),
        &[&[(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (2.5, 1.0), (2.5, 0.0)]],
    );
    point(run.glyphs[1].start, 2.0, 0.0);
    point(run.end, 3.0, 0.0);
    // what is pushed holds for the next glyph
    let run = drawn_in(&[(A, &[5, 0x30]), (B, &[6, 0x24])], "ab");
    same(
        &lines(&run),
        &[&[(0.0, 0.0), (3.0, 0.0)], &[(0.0, 0.0), (0.0, 2.0)]],
    );
    // the pen comes down at the start of every glyph, and of a subshape
    let run = drawn_in(&[(A, &[2]), (B, &[0x20])], "ab");
    same(&lines(&run), &[&[(0.0, 0.0), (2.0, 0.0)]]);
    let run = drawn_in(&[(A, &[2, 0x20, 7, B as u8, 0x20]), (B, &[0x10])], "a");
    same(&lines(&run), &[&[(2.0, 0.0), (3.0, 0.0), (5.0, 0.0)]]);
    // a subshape that leaves the pen up leaves it up for its caller, and its scale stays
    let run = drawn_in(&[(A, &[7, b'M', 0x20])], "a");
    same(
        &lines(&run),
        &[&[(0.0, 0.0), (0.0, 2.0), (1.0, 2.0), (1.0, 0.0)]],
    );
    point(
        drawn_in(&[(A, &[7, B as u8, 0x20]), (B, &[4, 3, 0x10])], "a").end,
        9.0,
        0.0,
    );
    // a scale of 0, by dividing or multiplying, leaves everything where it is from there on
    for code in [3, 4] {
        let run = drawn_in(&[(A, &[code, 0, 0x40])], "aMM");
        point(run.end, 0.0, 0.0);
        assert_eq!(
            (
                reason(&run.glyphs[0].stopped),
                reason(&run.glyphs[0].forgiven)
            ),
            (None, Some(R::BadState))
        );
    }
    // each glyph says where it began, and no glyph draws nothing and does not advance
    let face = ShxFace::new(shapes_font(10, &[]), None);
    let m = face.single(u32::from(b'M'));
    let run = face.run(&[m, None, m], false);
    assert_eq!(
        run.glyphs.iter().map(|g| g.start).collect::<Vec<_>>(),
        [[0.0, 0.0], [2.0, 0.0], [2.0, 0.0]]
    );
    assert!(run.glyphs[1].strokes.is_empty());
    point(run.end, 4.0, 0.0);
    // the pen draws glyph by glyph as well
    let mut pen = face.pen(false);
    pen.draw(m);
    assert_eq!(
        (pen.position(), pen.scale(), pen.is_closed()),
        ([2.0, 0.0], 1.0, false)
    );
}

#[test]
fn a_shapes_file_ends_a_glyph_at_what_cannot_be_done() {
    // a pop on nothing, a subshape no font has, code 15 and a fifth push end the glyph where it
    // stands; the string goes on from there
    let stops: [(&[u8], R); 4] = [
        (&[6], R::BadState),
        (&[7, 0xC8], R::SubshapeMissing),
        (&[0x0F], R::BadCode),
        (&[5, 5, 5, 5, 5], R::BadState),
    ];
    for (stop, why) in stops {
        let program = [&[0x40][..], stop, &[0x20]].concat();
        let run = drawn_in(&[(A, &program)], "aM");
        same(
            &lines(&run),
            &[&[(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (5.0, 2.0), (5.0, 0.0)]],
        );
        assert_eq!(reason(&run.glyphs[0].stopped), Some(why), "{stop:?}");
        assert_eq!(run.glyphs[1].stopped, None);
    }
    // what stops a subshape stops its caller, and an end code does not
    point(
        drawn_in(
            &[(A, &[0x10, 7, B as u8, 0x20]), (B, &[0x20, 6, 0x40])],
            "a",
        )
        .end,
        3.0,
        0.0,
    );
    point(
        drawn_in(&[(A, &[0x10, 7, B as u8, 0x20]), (B, &[0x20])], "a").end,
        5.0,
        0.0,
    );
    // subshape 0 is the header: it ends the glyph
    point(drawn_in(&[(A, &[0x10, 7, 0, 0x20])], "a").end, 1.0, 0.0);
    // a subshape that is not there is the question mark, and the glyph goes on
    let question: &[u8] = &[1, 0x4C, 2, 0x30, 0x44];
    let run = drawn_in(&[(0x3F, question), (A, &[2, 0x40, 7, 0x99, 1, 0x24])], "a");
    same(
        &lines(&run),
        &[&[(4.0, 0.0), (4.0, -4.0)], &[(7.0, 0.0), (7.0, 2.0)]],
    );
    assert_eq!(
        (
            reason(&run.glyphs[0].stopped),
            reason(&run.glyphs[0].forgiven)
        ),
        (None, Some(R::SubshapeMissing))
    );
    // a question mark that ends itself ends the glyph that asked for it
    point(
        drawn_in(&[(0x3F, &[6]), (A, &[0x10, 7, 0x99, 0x20])], "a").end,
        1.0,
        0.0,
    );
}

#[test]
fn a_unifont_forgives_and_ends_the_string() {
    // a pop with nothing pushed and a missing subshape pass unnoticed
    let run = drawn_in_unifont(&[(A, &[0x40, 6, 0x20])], "a");
    point(run.end, 6.0, 0.0);
    assert_eq!(
        (
            reason(&run.glyphs[0].stopped),
            reason(&run.glyphs[0].forgiven)
        ),
        (None, Some(R::BadState))
    );
    let run = drawn_in_unifont(&[(A, &[0x40, 7, 0, 200, 0x20])], "a");
    point(run.end, 6.0, 0.0);
    assert_eq!(reason(&run.glyphs[0].forgiven), Some(R::SubshapeMissing));
    point(
        drawn_in_unifont(
            &[(A, &[0x10, 7, 0, B as u8, 0x20]), (B, &[0x20, 6, 0x40])],
            "a",
        )
        .end,
        9.0,
        0.0,
    );
    // code 15 and a fifth push end the whole string, what was drawn staying
    for stop in [&[15][..], &[5, 5, 5, 5, 5]] {
        let face = ShxFace::new(
            unifont_font(&[(A, &[&[0x41][..], stop, &[0x20]].concat())]),
            None,
        );
        let mut pen = face.pen(false);
        let first = pen.draw(face.single(u32::from(A)));
        assert_eq!(first.strokes.len(), 1);
        assert!(first.stopped.is_some() && pen.is_closed());
        let second = pen.draw(face.single(u32::from(b'M')));
        assert!(second.strokes.is_empty());
        point(pen.position(), 4.0, 2.0);
    }
}

#[test]
fn vertical_only_code_applies_to_vertical_text_only() {
    // 14 followed by an 8 (two operands): kept for vertical text, skipped for horizontal
    let mut d = named("G", &[0x0E, 8, 0, 5, 0x20, 0]);
    d.push(0);
    let font = ShxFont::parse(&shapes(SHAPES10, &[(1, d)])).unwrap();
    point(font.strokes(1, true).unwrap().end, 2.0, 5.0);
    point(font.strokes(1, false).unwrap().end, 2.0, 0.0);
    let face = ShxFace::new(shapes_font(10, &[(A, &[14, 8, 0xFE, 0xFE, 0x40])]), None);
    let down = face.run(&singles(&face, "a"), true);
    same(&lines(&down), &[&[(0.0, 0.0), (-2.0, -2.0), (2.0, -2.0)]]);
    same(
        &lines(&face.run(&singles(&face, "a"), false)),
        &[&[(0.0, 0.0), (4.0, 0.0)]],
    );
}

#[test]
fn code_14_passes_the_next_command_as_each_kind_does() {
    let ended = |program: &[u8]| drawn_in(&[(A, program)], "a").end;
    // a shapes file passes a vector, a displacement, a subshape call and a pen code whole
    point(ended(&[0x40, 14, 0x40, 0x40]), 8.0, 0.0);
    point(ended(&[14, 8, 1, 2, 0x40]), 4.0, 0.0);
    point(ended(&[14, 14, 0x40, 0x40]), 4.0, 0.0);
    point(ended(&[14, 7, b'M', 0x40]), 4.0, 0.0);
    point(ended(&[14, 1, 0x40]), 4.0, 0.0);
    // of codes 3 and 4 it passes the code alone: the operand runs as a command
    point(ended(&[14, 3, 0x40, 0x20]), 6.0, 0.0);
    point(ended(&[14, 4, 0x40, 0x20]), 6.0, 0.0);
    // a series of displacements passed ends the glyph, and so does code 15
    point(ended(&[14, 9, 1, 2, 3, 4, 0, 0, 0x40]), 0.0, 0.0);
    point(ended(&[14, 9, 0, 0, 0x20]), 0.0, 0.0);
    point(ended(&[14, 15, 0x20]), 0.0, 0.0);
    point(ended(&[14]), 0.0, 0.0);
    // it does not pass an arc, and a series of arcs draws and takes one byte more
    point(ended(&[14, 12, 4, 4, 50, 0x20]), 6.0, 4.0);
    point(ended(&[14, 13, 4, 4, 50, 0, 0, 0x20, 0x24]), 4.0, 6.0);
    point(ended(&[14, 10, 3, 0x04, 0x20]), -4.0, 0.0);
    // left at a glyph's end it passes the next glyph's first command
    point(
        drawn_in(&[(A, &[0x10, 14]), (B, &[0x20, 2])], "ab").end,
        1.0,
        0.0,
    );

    // a unifont passes every command whole
    let ended = |program: &[u8]| drawn_in_unifont(&[(A, program)], "a").end;
    point(ended(&[14, 3, 4, 14, 0x40]), 0.0, 0.0);
    point(ended(&[14, 3, 0x40, 0x20]), 2.0, 0.0);
    point(ended(&[14, 9, 1, 2, 3, 4, 0, 0, 0x40]), 4.0, 0.0);
    point(ended(&[14, 10, 3, 0x12, 0x20]), 2.0, 0.0);
    point(ended(&[14, 11, 0, 0, 0, 3, 0x12, 0x20]), 2.0, 0.0);
    point(ended(&[14, 12, 4, 4, 50, 0x20]), 2.0, 0.0);
    point(ended(&[14, 7, 0, b'M', 0x20]), 2.0, 0.0);
    point(ended(&[14, 8, 1, 2, 0x20]), 2.0, 0.0);
    // and takes one byte more after the end of a series of arcs
    point(ended(&[14, 13, 4, 4, 50, 0, 0, 0x20, 0x24]), 0.0, 2.0);
    point(ended(&[14, 13, 4, 4, 50, 0, 0, 0, 0x20, 0x24]), 2.0, 2.0);
    // left at a glyph's end it goes with the glyph
    point(
        drawn_in_unifont(&[(A, &[0x10, 14]), (B, &[0x20, 2])], "ab").end,
        3.0,
        0.0,
    );
    // also before a big font's glyph
    let main = unifont_font(&[(A, &[0x10, 14])]);
    let big = big_font(&[10, 2, 0, 0], 0x5A, &[(0x5A40, &[0x20, 0x20])]);
    let face = ShxFace::new(main, Some(big));
    point(
        face.run(&[face.single(u32::from(A)), face.pair(0x5A, 0x40)], false)
            .end,
        5.0,
        0.0,
    );
}

#[test]
fn subshapes_nest_64_deep_and_no_deeper() {
    // glyph k draws a unit and calls glyph k + 1
    let chain = |last: u16| {
        let list: Vec<(u16, Vec<u8>)> = (100..last)
            .map(|k| (k, vec![0x10, 7, (k + 1) as u8]))
            .chain([(last, vec![0x10])])
            .collect();
        let borrowed: Vec<(u16, &[u8])> = list.iter().map(|(k, v)| (*k, v.as_slice())).collect();
        let font = shapes_font(10, &borrowed);
        font.strokes(100, false).unwrap()
    };
    let s = chain(160);
    point(s.end, 61.0, 0.0);
    assert_eq!(s.stopped, None);
    let s = chain(200);
    point(s.end, 64.0, 0.0);
    assert_eq!(reason(&s.stopped), Some(R::SubshapeDepth));
}

#[test]
fn subshape_missing_and_recursion_end_the_glyph() {
    let font = ShxFont::parse(&shapes(
        SHAPES10,
        &[
            (1, named("a", &[0x10, 7, 9, 0x20, 0])),
            (2, named("b", &[0x10, 7, 2, 0x20, 0])),
            (3, named("c", &[0x10, 7, 4, 0x20, 0])),
            (4, named("d", &[0x14, 7, 3, 0x20, 0])),
        ],
    ))
    .unwrap();
    // drawn up to the fault, and the fault is kept
    let s = font.strokes(1, false).unwrap();
    point(s.end, 1.0, 0.0);
    assert_eq!(reason(&s.stopped), Some(R::SubshapeMissing));
    assert!(s.stopped.unwrap().offset > SHAPES10.len());
    // a shape calling itself, or one of its callers
    let s = font.strokes(2, false).unwrap();
    point(s.end, 1.0, 0.0);
    assert_eq!(reason(&s.stopped), Some(R::SubshapeDepth));
    point(font.strokes(3, false).unwrap().end, 1.0, 1.0);
    // a glyph the file does not hold is the one error
    assert_eq!(font.strokes(5, false).unwrap_err().reason, R::NoSuchGlyph);
    // a unifont passes over a shape calling itself, where AutoCAD crashes
    let s = unifont_font(&[(A, &[0x10, 7, 0, A as u8, 0x20])])
        .strokes(u32::from(A), false)
        .unwrap();
    point(s.end, 3.0, 0.0);
    assert_eq!(
        (reason(&s.stopped), reason(&s.forgiven)),
        (None, Some(R::SubshapeDepth))
    );
}

#[test]
fn bad_programs_are_drawn_up_to_the_fault() {
    for (codes, stopped, forgiven) in [
        // dividing by 0 leaves a scale of 0 and the glyph goes on
        (vec![3, 0, 0x20], None, Some(R::BadState)),
        (vec![0x20, 6, 0x20], Some(R::BadState), None),
        (vec![0x20, 0x0F, 0x20], Some(R::BadCode), None),
        (vec![5; 17], Some(R::BadState), None),
    ] {
        let s = one(&codes);
        assert_eq!(
            (reason(&s.stopped), reason(&s.forgiven)),
            (stopped, forgiven),
            "{codes:?}"
        );
    }
    point(one(&[0x20, 6, 0x20]).end, 2.0, 0.0);
    // a cut operand reads zeros past the end of the file
    let font = ShxFont::parse(&shapes(SHAPES10, &[(1, named("G", &[0x20, 8, 5]))])).unwrap();
    let s = font.strokes(1, false).unwrap();
    point(s.end, 7.0, 0.0);
    assert_eq!(
        (reason(&s.stopped), reason(&s.forgiven)),
        (None, Some(R::BadCode))
    );
}

#[test]
fn a_shapes_file_is_read_straight_on_past_a_record() {
    // a name without its terminator runs to the next zero byte, wherever it is: here the one
    // that ends the next record's empty name, so the shape runs that record's program
    let font = ShxFont::parse(&shapes(
        SHAPES10,
        &[(1, b"AB".to_vec()), (2, named("", &[0x30, 0]))],
    ))
    .unwrap();
    let glyph = font.glyph(1).unwrap();
    assert_eq!((glyph.name, glyph.definition), (&b"AB"[..], &[][..]));
    let s = font.strokes(1, false).unwrap();
    point(s.end, 3.0, 0.0);
    assert_eq!(
        (reason(&s.stopped), reason(&s.forgiven)),
        (None, Some(R::BadCode))
    );
    point(font.strokes(2, false).unwrap().end, 3.0, 0.0);
    // a cut operand takes the next record's bytes: 8 reads (5, 0), then 0x20 runs
    let font = ShxFont::parse(&shapes(
        SHAPES10,
        &[(1, named("", &[8, 5])), (2, named("", &[0x20, 0]))],
    ))
    .unwrap();
    point(font.strokes(1, false).unwrap().end, 7.0, 0.0);
    // a unifont's records stand apart: the cut operand reads zeros
    let font = ShxFont::parse(&unifont(
        &named("U", &[9, 2, 0, 0, 0, 0]),
        &[(1, named("", &[8, 5])), (2, named("", &[0x20, 0]))],
    ))
    .unwrap();
    let s = font.strokes(1, false).unwrap();
    point(s.end, 5.0, 0.0);
    assert_eq!(reason(&s.forgiven), Some(R::BadCode));
    // and a name without its terminator leaves the record no program
    let font = ShxFont::parse(&unifont(
        &named("U", &[9, 2, 0, 0, 0, 0]),
        &[(1, b"AB".to_vec()), (2, named("", &[0x20, 0]))],
    ))
    .unwrap();
    assert_eq!(font.glyph(1).unwrap().name, b"AB");
    assert!(font.strokes(1, false).unwrap().strokes.is_empty());
}

#[test]
fn zero_padding_and_garbage_after_the_end_code_draw_nothing() {
    for tail in [&[0, 0, 0, 0][..], &[0x55, 0x0F, 7, 99, 6]] {
        let record = [&named("", &[0x20, 0])[..], tail].concat();
        let font = ShxFont::parse(&shapes(
            SHAPES10,
            &[(1, record.clone()), (2, named("", &[0x10, 0]))],
        ))
        .unwrap();
        let s = font.strokes(1, false).unwrap();
        assert_eq!(s.strokes.len(), 1);
        point(s.end, 2.0, 0.0);
        assert_eq!((s.stopped, s.forgiven), (None, None));
        let font = ShxFont::parse(&bigfont(
            &named("B", &[9, 2, 0, 0]),
            &[(0x81, 0x9F)],
            &[(0x8140, record)],
        ))
        .unwrap();
        assert_eq!(font.strokes(0x8140, false).unwrap().strokes.len(), 1);
    }
}

#[test]
fn records_past_the_end_of_the_file_are_tolerated() {
    let full = shapes(
        SHAPES11,
        &[
            (0, named("F", &[9, 2, 0, 0])),
            (65, named("A", &[0x20, 0x14, 0])),
            (66, named("B", &[0x30, 0x30, 0])),
        ],
    );
    let whole = ShxFont::parse(&full).unwrap();
    assert_eq!((whole.glyphs().count(), whole.cut_records()), (2, 0));
    // cut inside the last record: it is kept as far as it goes and reads as zeros past the end
    let font = ShxFont::parse(&full[..full.len() - 2]).unwrap();
    assert_eq!((font.glyphs().count(), font.cut_records()), (2, 1));
    assert_eq!(font.glyph(66).unwrap().definition, [0x30]);
    point(font.strokes(66, false).unwrap().end, 3.0, 0.0);
    point(font.strokes(65, false).unwrap().end, 2.0, 1.0);
    // cut before the last record: that one is not in the font
    let font = ShxFont::parse(&full[..full.len() - 5]).unwrap();
    assert_eq!((font.glyphs().count(), font.cut_records()), (1, 1));
    assert!(font.glyph(66).is_none());
    // a bigfont slot pointing past the end is passed over, the rest stays
    let mut big = bigfont(
        &named("B", &[9, 2, 0, 0]),
        &[(0x81, 0x9F)],
        &[
            (0x8140, named("", &[0x20, 0])),
            (0x8141, named("", &[0x30, 0])),
        ],
    );
    let len = big.len();
    big.truncate(len - 3);
    let font = ShxFont::parse(&big).unwrap();
    assert_eq!((font.glyphs().count(), font.cut_records()), (1, 1));
    point(font.strokes(0x8140, false).unwrap().end, 2.0, 0.0);
}

#[test]
fn truncated_header_or_index_is_typed_error() {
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
        bigfont(
            &named("B", &[9, 2, 0, 0]),
            &[(0x81, 0xFE)],
            &[(0x8140, named("", &[0x20, 0]))],
        ),
    ];
    // where the records start: after the heading and the count, or after the index
    let tables = [24 + 6 + 2 * 4, 25 + 2, 25 + 6 + 4 + 7 * 8];
    for (full, table) in files.iter().zip(tables) {
        ShxFont::parse(full).unwrap();
        for cut in 0..full.len() {
            // every prefix either parses or fails with a typed error; never panics
            match ShxFont::parse(&full[..cut]) {
                Ok(_) => assert!(cut >= table, "{cut}"),
                Err(e) => {
                    assert!(matches!(e.reason, R::Truncated | R::BadHeader), "{e}");
                    assert!(cut < table, "{cut}");
                }
            }
        }
    }
}

#[test]
fn bigfont_glyph_scales_by_its_own_font_and_the_pen_goes_on() {
    let main = shapes_font(10, &[]);
    let big = big_font(&[20, 4, 0, 0], 0x5A, &[(0x5A40, &[1, 0x8A])]);
    let face = ShxFace::new(main, Some(big));
    close(face.above(), 10.0);
    let m = face.single(u32::from(b'M'));
    let run = face.run(&[m, face.pair(0x5A, 0x40), m], false);
    // 8 units of a font 20 high are 4 of the main font's 10
    point(run.glyphs[1].start, 2.0, 0.0);
    point(run.glyphs[2].start, -2.0, -4.0);
    // bytes of a code page: a lead byte and its trail are one glyph
    let glyphs = face.glyphs_of_bytes(b"MZ@M");
    assert_eq!(glyphs.len(), 3);
    assert_eq!(glyphs[1], face.pair(0x5A, 0x40));
    assert_eq!(face.run(&glyphs, false), run);
}

#[test]
fn bigfont_subshape_it_lacks_is_the_main_fonts_at_that_fonts_size() {
    // special.shx builds its small figures so
    let main = shapes_font(6, &[(u16::from(b'1'), &[0x60])]);
    let big = big_font(&[21, 7, 2, 0], 0x7E, &[(0x7E21, &[7, b'1', 0x70])]);
    let face = ShxFace::new(main, Some(big));
    let run = face.run(&[face.pair(0x7E, 0x21)], false);
    // the figure is 6 of the main font's units wide, the 7 after it a third of a height
    same(&lines(&run), &[&[(0.0, 0.0), (6.0, 0.0), (8.0, 0.0)]]);
    assert_eq!(
        (
            run.glyphs[0].stopped.clone(),
            run.glyphs[0].forgiven.clone()
        ),
        (None, None)
    );
    // alone, the big font has no such shape and no question mark: the glyph ends there
    let alone = big_font(&[21, 7, 2, 0], 0x7E, &[(0x7E21, &[7, b'1', 0x70])]);
    let s = alone.strokes(0x7E21, false).unwrap();
    assert!(s.strokes.is_empty());
    assert_eq!(reason(&s.stopped), Some(R::SubshapeMissing));
}

/// An extended big font of 20 above with the width `head` gives, a primitive 0x50 that draws
/// right 8 and up 8 and lifts the pen, and the glyph 0x5A50; drawn before a mark of the main
/// font, which is 10 above.
fn referred(head: &[u8], program: &[u8], extra: &[(u16, &[u8])]) -> ShxRun {
    let mut list: Vec<(u16, &[u8])> = extra.to_vec();
    list.push((0x50, &[1, 0x80, 0x84, 2]));
    list.push((0x5A50, program));
    let face = ShxFace::new(
        shapes_font(10, &[(0x3F, &[1, 0x4A])]),
        Some(big_font(head, 0x5A, &list)),
    );
    face.run(
        &[face.pair(0x5A, 0x50), face.single(u32::from(b'M'))],
        false,
    )
}

#[test]
fn bigfont_extended_reference_is_placed_and_scaled() {
    let head: &[u8] = &[20, 0, 0, 20, 0];
    // 7, 0, number (high byte first), base x, base y, width, height
    let plain: &[u8] = &[7, 0, 0, 0x50, 0, 0, 20, 20, 0x10];
    // the primitive runs at width / above * (W + 1) / W across and height / above upward
    let run = referred(head, plain, &[]);
    let found = lines(&run);
    assert_eq!(found[0].len(), 3);
    point(found[0][1], 4.2, 0.0);
    point(found[0][2], 4.2, 4.0);
    // the pen stays where the primitive took it, less above + 3 across
    point(run.glyphs[1].start, -7.375, 4.0);
    assert_eq!(
        (
            run.glyphs[0].stopped.clone(),
            run.glyphs[0].forgiven.clone()
        ),
        (None, None)
    );
    // the base is scaled like a displacement
    let run = referred(head, &[7, 0, 0, 0x50, 3, 4, 10, 20, 0x10], &[]);
    let found = lines(&run);
    point(found[0][0], 1.5, 2.0);
    point(found[0][1], 3.6, 2.0);
    point(run.glyphs[1].start, -3.4375, 4.0);
    // a scale before it holds through it
    let run = referred(head, &[3, 2, 7, 0, 0, 0x50, 3, 4, 10, 20, 0x10, 4, 2], &[]);
    let found = lines(&run);
    point(found[0][0], 0.75, 1.0);
    point(found[0][1], 1.8, 1.0);
    point(run.glyphs[1].start, -1.71875, 2.0);
    // W is the fourth byte of the header, or above when it is 0
    let end = |head: &[u8]| lines(&referred(head, plain, &[]))[0][1];
    point(end(&[20, 0, 0, 10, 0]), 4.4, 0.0);
    point(end(&[20, 4, 0, 0]), 4.2, 0.0);
    point(end(&[10, 0, 0, 40, 0]), 16.4, 0.0);
    // a width of 0 collapses the primitive and still moves the pen
    let found = lines(&referred(head, &[7, 0, 0, 0x50, 0, 0, 0, 20, 0x10], &[]));
    point(found[0][1], 0.0, 0.0);
    point(found[0][2], 0.0, 4.0);
    // primitive 0 draws nothing and still moves the pen
    let run = referred(head, &[0x10, 7, 0, 0, 0, 0, 0, 20, 20, 0x10], &[]);
    point(run.glyphs[0].end, -11.075, 0.0);
}

#[test]
fn bigfont_extended_reference_edge_cases() {
    let head: &[u8] = &[20, 0, 0, 20, 0];
    // an arc in a primitive keeps its bulge between its mapped ends, so it stays an arc under
    // an uneven frame
    let half: (u16, &[u8]) = (0x51, &[12, 40, 0, 127]);
    let run = referred(head, &[7, 0, 0, 0x51, 0, 0, 10, 20], &[half]);
    let stroke = run.glyphs[0].strokes[0];
    point(stroke.to, 10.5, 0.0);
    let arc = stroke.arc.unwrap();
    close(arc.sweep, PI);
    close(arc.radius, 5.25);
    // a whole turn of code 10 under an uneven frame comes in two halves between mapped ends
    let turn: (u16, &[u8]) = (0x51, &[10, 20, 0x00]);
    let run = referred(head, &[7, 0, 0, 0x51, 0, 0, 10, 20], &[turn]);
    let strokes = &run.glyphs[0].strokes;
    assert_eq!(strokes.len(), 2);
    point(strokes[0].to, -10.5, 0.0);
    point(strokes[1].to, 0.0, 0.0);
    close(strokes[0].arc.unwrap().sweep, PI);
    // under an even one it is one arc, its centre and radius mapped
    let run = referred(&[20, 0, 0, 0, 0], &[7, 0, 0, 0x51, 0, 0, 20, 21], &[turn]);
    let strokes = &run.glyphs[0].strokes;
    assert_eq!(strokes.len(), 1);
    let arc = strokes[0].arc.unwrap();
    point(arc.center, -10.5, 0.0);
    close(arc.radius, 10.5);
    close(arc.sweep, 2.0 * PI);
    // a primitive that is not there draws the question mark in its box
    let run = referred(head, &[7, 0, 0, 0x99, 0, 0, 10, 20], &[]);
    same(&lines(&run)[..1], &[&[(0.0, 0.0), (-1.05, -2.0)]]);
    assert_eq!(reason(&run.glyphs[0].forgiven), Some(R::SubshapeMissing));
    // what ends a primitive ends it alone: the glyph goes on after it
    let popping: (u16, &[u8]) = (0x51, &[1, 0x10, 6, 0x10]);
    let run = referred(head, &[7, 0, 0, 0x51, 0, 0, 20, 20, 1, 0x84], &[popping]);
    assert_eq!(
        (
            reason(&run.glyphs[0].stopped),
            reason(&run.glyphs[0].forgiven)
        ),
        (None, Some(R::BadState))
    );
    let strokes = &run.glyphs[0].strokes;
    assert_eq!(strokes.len(), 2);
    close(strokes[1].to[1] - strokes[1].from[1], 4.0);
    // an extended reference inside a primitive ends the glyph
    let inner: (u16, &[u8]) = (0x51, &[0x10, 7, 0, 0, 0x50, 0, 0, 20, 20, 0x10]);
    let run = referred(head, &[7, 0, 0, 0x51, 0, 0, 20, 20, 0x40], &[inner]);
    assert_eq!(run.glyphs[0].strokes.len(), 1);
    assert_eq!(reason(&run.glyphs[0].stopped), Some(R::SubshapeDepth));
    // what is pushed is a place on the page, through a primitive too
    let face = ShxFace::new(
        shapes_font(10, &[]),
        Some(big_font(
            head,
            0x7E,
            &[
                (0x51, &[5, 0x80]),
                (0x52, &[6, 0x84]),
                (
                    0x7E64,
                    &[
                        7, 0, 0, 0x51, 0, 0, 20, 20, 0x10, 7, 0, 0, 0x52, 0, 0, 20, 20, 0x10,
                    ],
                ),
            ],
        )),
    );
    let found = lines(&face.run(&[face.pair(0x7E, 0x64)], false));
    point(found[2][0], 0.0, 0.0);
    point(found[2][1], 0.0, 4.0);
    // a main font's subshape inside a primitive stands under the primitive's frame
    let face = ShxFace::new(
        shapes_font(10, &[(u16::from(b'1'), &[0x40])]),
        Some(big_font(
            head,
            0x7E,
            &[(0x50, &[7, b'1']), (0x7E50, &[7, 0, 0, 0x50, 0, 0, 20, 20])],
        )),
    );
    same(
        &lines(&face.run(&[face.pair(0x7E, 0x50)], false)),
        &[&[(0.0, 0.0), (2.1, 0.0)]],
    );
}

#[test]
fn face_says_which_font_draws_a_code() {
    let line: &[u8] = &[0x40];
    let (t, b, q) = (u16::from(b't'), u16::from(b'b'), 0x3F);
    let of = |glyph: Option<ShxFaceGlyph<'_>>, font: &ShxFont| {
        glyph.is_some_and(|g| std::ptr::eq(g.font(), font))
    };
    // a code is the font's, and else the big font's
    let face = ShxFace::new(
        shapes_font(10, &[(t, line)]),
        Some(big_font(&[20, 4, 0, 0], 0x81, &[(t, line), (b, line)])),
    );
    assert!(of(face.single(u32::from(t)), face.main()));
    assert!(of(face.single(u32::from(b)), face.big().unwrap()));
    assert_eq!(face.single(u32::from(b)).unwrap().code(), u32::from(b));
    assert_eq!(
        face.single(u32::from(b)).unwrap().glyph().definition,
        [0x40, 0]
    );
    // code 0 is a font's header and draws nothing
    assert!(face.single(0).is_none() && face.pair(0, 0).is_none() && face.typed(0).is_none());
    // lead bytes are the big font's, and a face without one has none
    assert!(face.is_lead_byte(0x81) && !face.is_lead_byte(0x41));
    assert!(!ShxFace::new(shapes_font(10, &[]), None).is_lead_byte(0x81));

    // a unifont keeps to itself but for a space
    let space = u16::from(b' ');
    let face = ShxFace::new(
        unifont_font(&[(space, line), (t, line), (0x8140, line)]),
        Some(big_font(
            &[20, 4, 0, 0],
            0x81,
            &[(space, line), (b, line), (t, line), (0x8141, line)],
        )),
    );
    assert!(of(face.single(u32::from(space)), face.big().unwrap()));
    assert!(of(face.single(u32::from(t)), face.main()));
    assert!(face.single(u32::from(b)).is_none());
    // a pair is the big font's alone
    assert!(face.pair(0x81, 0x40).is_none());
    assert!(of(face.pair(0x81, 0x41), face.big().unwrap()));
    assert!(of(face.single(0x8140), face.main()));

    // what no font has is the question mark, the main font's first
    let big = big_font(&[20, 4, 0, 0], 0x81, &[(q, line)]);
    let face = ShxFace::new(shapes_font(10, &[(q, line)]), Some(big.clone()));
    assert!(of(face.single(u32::from(b'x')), face.main()));
    assert!(of(face.pair(0x81, 0x50), face.main()));
    assert_eq!(face.single(u32::from(b'x')), face.missing());
    assert_eq!(face.missing().unwrap().code(), 0x3F);
    let face = ShxFace::new(shapes_font(10, &[(t, line)]), Some(big.clone()));
    assert!(of(face.single(u32::from(b'x')), face.big().unwrap()));
    let bare = ShxFace::new(shapes_font(10, &[(t, line)]), None);
    assert!(bare.single(u32::from(b'x')).is_none() && bare.missing().is_none());
    // a unifont has them the other way round, and a typed code keeps a unifont to itself
    let face = ShxFace::new(
        unifont_font(&[(t, line), (q, line)]),
        Some(big_font(&[20, 4, 0, 0], 0x81, &[(b, line), (q, line)])),
    );
    assert!(of(face.missing(), face.big().unwrap()));
    assert!(of(face.typed(u32::from(t)), face.main()));
    assert!(of(face.typed(u32::from(b)), face.main()));
    assert_eq!(face.typed(u32::from(b)).unwrap().code(), 0x3F);
    let face = ShxFace::new(shapes_font(10, &[(t, line)]), Some(big));
    // beside a shapes file a typed code is as any other: here the big font's question mark
    assert!(of(face.typed(u32::from(b)), face.big().unwrap()));
    assert_eq!(face.typed(u32::from(b)), face.single(u32::from(b)));

    // a shape is named in the main font alone, whatever the case
    let main = ShxFont::parse(&shapes(
        SHAPES10,
        &[
            (0, named("made", &[10, 2, 0, 0])),
            (65, named("CAP", &[0x40, 0])),
        ],
    ))
    .unwrap();
    let face = ShxFace::new(main, None);
    assert_eq!(face.named("cap").unwrap().code(), 65);
    assert!(face.named("cup").is_none() && face.named("made").is_none());
}

#[test]
fn bytes_are_shared_and_a_clone_is_cheap() {
    let file = shapes(
        SHAPES10,
        &[(0, named("F", &[9, 2, 0, 0])), (65, named("A", &[0x20, 0]))],
    );
    let bytes: Arc<[u8]> = Arc::from(file.as_slice());
    let font = ShxFont::from_shared(Arc::clone(&bytes)).unwrap();
    // the font holds the caller's bytes, not a copy, and a glyph is a view into them
    assert!(Arc::ptr_eq(font.bytes(), &bytes));
    let definition = font.glyph(65).unwrap().definition;
    assert!(bytes.as_ptr_range().contains(&definition.as_ptr()));
    // a clone shares them too, and so does a face
    let before = Arc::strong_count(&bytes);
    let clone = font.clone();
    assert!(Arc::ptr_eq(clone.bytes(), &bytes));
    assert_eq!(Arc::strong_count(&bytes), before + 1);
    assert_eq!(clone, font);
    let face = ShxFace::new(clone, None);
    assert!(Arc::ptr_eq(face.main().bytes(), &bytes));
    // parse copies once
    let parsed = ShxFont::parse(&file).unwrap();
    assert!(!Arc::ptr_eq(parsed.bytes(), &bytes));
    assert_eq!(parsed, font);
    assert_eq!(&parsed.bytes()[..], file.as_slice());
}

#[test]
fn work_is_bounded() {
    // a fan of subshapes, each calling the next twice, runs out of steps and ends
    let fan: Vec<(u16, Vec<u8>)> = (100..160u16)
        .map(|k| (k, vec![7, (k + 1) as u8, 7, (k + 1) as u8]))
        .chain([(160, vec![0x10])])
        .collect();
    let borrowed: Vec<(u16, &[u8])> = fan.iter().map(|(k, v)| (*k, v.as_slice())).collect();
    let s = shapes_font(10, &borrowed).strokes(100, false).unwrap();
    assert!(s.strokes.len() <= MAX_STEPS);
    assert_eq!(reason(&s.stopped), Some(R::TooManySteps));
    // 1000 strokes a glyph, called 100 times: more commands than a glyph may run
    let body = vec![0x10; 1000];
    let caller = [7, 2].repeat(100);
    let font = ShxFont::parse(&shapes(
        SHAPES10,
        &[(1, named("c", &caller)), (2, named("b", &body))],
    ))
    .unwrap();
    let s = font.strokes(1, false).unwrap();
    assert!(s.strokes.len() <= MAX_STROKES && s.strokes.len() > 60_000);
    assert_eq!(reason(&s.stopped), Some(R::TooManySteps));
    // a series spends steps as commands do
    let mut series = vec![9];
    series.extend([1, 1].repeat(30_000));
    series.extend([0, 0]);
    let calls = [7, 1].repeat(3000);
    let run = drawn_in(&[(1, &series), (u16::from(b'A'), &calls)], &"A".repeat(4));
    assert!(run
        .glyphs
        .iter()
        .all(|g| g.strokes.len() <= MAX_STROKES && g.stopped.is_some()));
    // a scale past any font's ends the glyph, and cannot climb from glyph to glyph either
    let mut big = [4, 255].repeat(2000);
    big.push(0xF0);
    let s = shapes_font(10, &[(A, &big)])
        .strokes(u32::from(A), false)
        .unwrap();
    assert!(s.strokes.is_empty() && s.end.iter().all(|v| v.is_finite()));
    assert_eq!(reason(&s.stopped), Some(R::BadState));
    let run = drawn_in(&[(A, &[4, 255, 0xF0])], &"a".repeat(1000));
    assert!(run.end.iter().all(|v| v.is_finite()));
    // in a unifont too, a caller's with it
    let font = unifont_font(&[
        (B, &[4, 255, 4, 255, 4, 255, 4, 255]),
        (A, &[7, 0, B as u8, 0x40]),
    ]);
    let s = font.strokes(u32::from(A), false).unwrap();
    assert!(s.strokes.is_empty() && s.stopped.is_some());
    // whole turns under an uneven frame are two strokes a command: the stroke cap ends the glyph
    let turns = [10, 5, 0].repeat(40_000);
    let big = big_font(
        &[20, 0, 0, 20, 0],
        0x7E,
        &[(0x50, &turns), (0x7E50, &[7, 0, 0, 0x50, 0, 0, 10, 20])],
    );
    let s = big.strokes(0x7E50, false).unwrap();
    assert_eq!(s.strokes.len(), MAX_STROKES);
    assert_eq!(reason(&s.stopped), Some(R::TooManyStrokes));
    // a pen runs out of its allowance over a string, however its glyphs spend, and then is closed
    let mut many = vec![2, 9];
    many.extend([1, 1].repeat(30_000));
    many.extend([0, 0]);
    let face = ShxFace::new(
        shapes_font(10, &[(1, &many), (u16::from(b'A'), &[7, 1, 7, 1, 0x10])]),
        None,
    );
    let mut pen = face.pen(false);
    let mut total = 0;
    for _ in 0..80 {
        total += pen.draw(face.single(u32::from(b'A'))).strokes.len();
    }
    assert!(pen.is_closed() && total <= 1 << 22);
    assert!(pen.position().iter().all(|v| v.is_finite()));
    // commands that draw nothing spend the allowance too: a unifont passing a long series
    let mut passed = vec![14, 9];
    passed.extend([1, 1].repeat(30_000));
    passed.extend([0, 0]);
    let face = ShxFace::new(
        unifont_font(&[(1, &passed), (A, &[7, 0, 1, 7, 0, 1, 0x10])]),
        None,
    );
    let mut pen = face.pen(false);
    let drawn: Vec<ShxStrokes> = (0..80)
        .map(|_| pen.draw(face.single(u32::from(A))))
        .collect();
    assert!(pen.is_closed());
    let whole = drawn
        .iter()
        .filter(|s| s.stopped.is_none() && s.strokes.len() == 1)
        .count();
    assert_eq!(whole, (1 << 22) / 60_005);
    assert_eq!(reason(&drawn[whole].stopped), Some(R::TooManySteps));
    assert!(drawn[whole + 1..].iter().all(|s| s.strokes.is_empty()));
}

#[test]
fn file_over_8_mib_refused() {
    let mut bytes = shapes(SHAPES10, &[(1, named("a", &[0x10, 0]))]);
    bytes.resize(MAX_FILE_BYTES + 1, 0);
    assert_eq!(ShxFont::parse(&bytes).unwrap_err().reason, R::FileTooLarge);
    assert_eq!(
        ShxFont::from_shared(Arc::from(bytes.as_slice()))
            .unwrap_err()
            .reason,
        R::FileTooLarge
    );
    bytes.truncate(MAX_FILE_BYTES);
    ShxFont::parse(&bytes).unwrap();
}

#[test]
fn long_glyphs_are_accepted() {
    // a record is a view into the file: its length is bounded by the file alone
    let mut long = vec![0];
    long.extend(vec![0x10; 60_000]);
    long.push(0);
    let font = ShxFont::parse(&shapes(SHAPES10, &[(1, long.clone())])).unwrap();
    assert_eq!(font.glyph(1).unwrap().definition.len(), 60_001);
    let s = font.strokes(1, false).unwrap();
    assert_eq!((s.strokes.len(), s.stopped), (60_000, None));
    let big = bigfont(
        &named("B", &[9, 2, 0, 0]),
        &[(0x81, 0xFE)],
        &[(0x8140, long)],
    );
    assert_eq!(
        ShxFont::parse(&big)
            .unwrap()
            .strokes(0x8140, false)
            .unwrap()
            .strokes
            .len(),
        60_000
    );
}

#[test]
fn glyph_count_over_65536_refused() {
    // only a unifont can hold more records than numbers: empty ones, four bytes each
    let mut v = UNIFONT.to_vec();
    v.extend_from_slice(&u16::MAX.to_le_bytes());
    for n in 0..=65_536u32 {
        v.extend_from_slice(&(n as u16).to_le_bytes());
        v.extend_from_slice(&[0, 0]);
    }
    assert_eq!(ShxFont::parse(&v).unwrap_err().reason, R::TooManyGlyphs);
    // 65,536 records load: less shape 0 and the last, which is empty and starts at the file's end
    v.truncate(v.len() - 4);
    assert_eq!(ShxFont::parse(&v).unwrap().glyphs().count(), 65_534);
}

#[test]
#[expect(
    clippy::let_underscore_must_use,
    reason = "only a panic fails this test"
)]
fn mutated_files_never_panic() {
    // the deterministic stand-in for a fuzz corpus: flip every byte of valid files of each layout
    let main = shapes(
        SHAPES10,
        &[
            (0, named("F", &[9, 2, 0, 0])),
            (63, named("", &[0x14, 0])),
            (
                65,
                named("A", &[0x20, 7, 66, 0x0A, 5, 0x12, 0x0C, 4, 4, 100, 0]),
            ),
            (66, named("B", &[0x14, 5, 0x0E, 9, 1, 1, 0, 0, 6, 0])),
        ],
    );
    let big = bigfont(
        &named("B", &[20, 0, 2, 20, 0]),
        &[(0x81, 0xFE)],
        &[
            (0x41, named("", &[0x0A, 3, 0x04, 0])),
            (
                0x8140,
                named("", &[0x20, 7, 0, 0x81, 0x41, 1, 2, 10, 20, 7, 66, 0]),
            ),
            (
                0x8141,
                named(
                    "",
                    &[0x0B, 1, 2, 0, 9, 0x93, 7, 0x41, 0x0D, 1, 1, 9, 0, 0, 0],
                ),
            ),
        ],
    );
    let files = [
        main.clone(),
        shapes(
            SHAPES11,
            &[(300, b"NOEND".to_vec()), (301, named("", &[8, 1]))],
        ),
        unifont(
            &named("U", &[9, 2, 0, 1, 0, 0]),
            &[
                (65, named("A", &[0x20, 7, 0, 66, 0x0D, 2, 2, 50, 0, 0, 0])),
                (66, named("B", &[0x14, 0x0E, 0x0B, 1, 2, 0, 9, 0x13, 6, 0])),
            ],
        ),
        big.clone(),
    ];
    let sound_main = ShxFont::parse(&main).unwrap();
    let sound_big = ShxFont::parse(&big).unwrap();
    for full in &files {
        for at in 0..full.len() {
            for flip in [0x00u8, 0x01, 0x7F, 0x80, 0xFF] {
                let mut bytes = full.clone();
                bytes[at] ^= flip;
                let Ok(font) = ShxFont::parse(&bytes) else {
                    continue;
                };
                let codes: Vec<u32> = font.glyphs().map(|g| g.code).collect();
                for &code in &codes {
                    let _: Result<_, _> = font.strokes(code, false);
                    let _: Result<_, _> = font.strokes(code, true);
                }
                // and as either font of a face, one pen for the lot
                let faces = [
                    ShxFace::new(font.clone(), Some(sound_big.clone())),
                    ShxFace::new(sound_main.clone(), Some(font.clone())),
                ];
                for face in &faces {
                    let mut glyphs: Vec<_> = codes
                        .iter()
                        .map(|&code| face.pair((code >> 8) as u8, code as u8))
                        .collect();
                    glyphs.extend(face.glyphs_of_bytes(b"AB\x81\x40\x81\x41?"));
                    for vertical in [false, true] {
                        let run = face.run(&glyphs, vertical);
                        assert!(run.end.iter().all(|v| v.is_finite()));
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
            "glyph {} {:?}: {} strokes, ends {:?}, stopped {:?}, forgiven {:?}",
            g.code,
            g.name_lossy(),
            s.strokes.len(),
            s.end,
            s.stopped,
            s.forgiven
        );
    }
}

fn shx_files_under(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            shx_files_under(&path, out);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("shx"))
        {
            out.push(path);
        }
    }
}

/// Set ACADRUST_SHX_CORPUS to a folder of compiled files to run every one of them through the
/// reader: a file with one of the six headings must load, and every glyph must expand, both ways
/// up, to finite strokes within the limits. Without the variable this does nothing (the log says).
#[test]
fn real_corpus_from_environment_if_given() {
    let Ok(root) = std::env::var("ACADRUST_SHX_CORPUS") else {
        eprintln!("ACADRUST_SHX_CORPUS not set: no real files checked");
        return;
    };
    let mut files = Vec::new();
    shx_files_under(std::path::Path::new(&root), &mut files);
    files.sort();
    let (mut fonts, mut glyphs, mut stopped, mut refused) = (0, 0, 0, 0);
    for path in &files {
        let bytes = std::fs::read(path).unwrap();
        let headed = [
            "shapes 1.0",
            "shapes 1.1",
            "unifont 1.0",
            "unifont 1.1",
            "bigfont 1.0",
            "bigfont 1.1",
        ]
        .iter()
        .any(|kind| bytes.starts_with(format!("AutoCAD-86 {kind}\r\n\x1a").as_bytes()));
        let font = match ShxFont::parse(&bytes) {
            Ok(font) => font,
            Err(error) => {
                // a file with a heading is refused only when it ends inside its header or index
                assert!(
                    !headed || error.reason == R::Truncated,
                    "{}: {error}",
                    path.display()
                );
                eprintln!("{}: {error}", path.display());
                refused += 1;
                continue;
            }
        };
        fonts += 1;
        for glyph in font.glyphs() {
            glyphs += 1;
            for vertical in [false, true] {
                let s = font.strokes(glyph.code, vertical).unwrap();
                assert!(s.strokes.len() <= MAX_STROKES);
                let finite = s
                    .strokes
                    .iter()
                    .all(|k| k.from.iter().chain(&k.to).all(|v| v.is_finite()));
                assert!(
                    finite && s.end.iter().all(|v| v.is_finite()),
                    "{}#{}",
                    path.display(),
                    glyph.code
                );
                stopped += usize::from(s.stopped.is_some() && !vertical);
            }
        }
    }
    eprintln!(
        "{} files: {fonts} fonts, {glyphs} glyphs, {stopped} ended early, {refused} files refused",
        files.len()
    );
    assert!(fonts > 0);
}
