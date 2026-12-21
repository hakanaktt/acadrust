//! Compiled SHX reader: files laid out as shipped fonts are, and programs drawn as AutoCAD draws
//! them. Every file here is built by the encoders below from the description of the format
//! (`cadsmith/shxio`, `docs/shx.md`, MIT); no real font is used or shipped. The expected strokes
//! are the ones that project measured in AutoCAD.
use acadrust::shx::ShxFont;

const SHAPES10: &[u8] = b"AutoCAD-86 shapes 1.0\r\n\x1a";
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
fn shapes(glyphs: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut v = SHAPES10.to_vec();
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

/// A shapes file of these programs, without a header.
fn shapes_of(list: &[(u16, &[u8])]) -> ShxFont {
    ShxFont::parse(&shapes(&programs(list))).expect("a sound shapes file")
}

/// Where the pen ends after glyph 1 of a shapes file whose glyph 1 is `codes`, and how many
/// strokes it made. A glyph the reader refuses draws nothing, which is told apart from one
/// drawn by the count.
fn drawn(codes: &[u8]) -> ([f64; 2], usize) {
    drawn_from(&shapes_of(&[(1, codes)]), 1)
}

fn drawn_from(font: &ShxFont, code: u32) -> ([f64; 2], usize) {
    match font.strokes(code, false) {
        Ok(s) => (s.end, s.strokes.len()),
        Err(e) => panic!("glyph {code} is refused where AutoCAD draws it: {e}"),
    }
}

fn point(p: [f64; 2], x: f64, y: f64) {
    assert!(
        (p[0] - x).abs() < 1e-9 && (p[1] - y).abs() < 1e-9,
        "{p:?} != ({x}, {y})"
    );
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

#[test]
fn bigfont_laid_out_as_the_compiler_writes_it_loads_whole() {
    let bytes = bigfont(
        &named("Big one", &[20, 4, 2, 0]),
        &[(0x81, 0x9F), (0xE0, 0xFC)],
        &[
            (0x8140, named("FIRST", &[0x20, 0x14, 0])),
            (0xE040, named("", &[0x40, 0])),
            (0x41, named("", &[0x10, 0])),
        ],
    );
    let font = ShxFont::parse(&bytes).expect("a bigfont as shipped ones are laid out");
    // the lead byte ranges are pairs of 16-bit numbers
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
    // the unused slots of the hash table are no glyphs, and shape 0 is the header
    assert_eq!(
        font.glyphs().map(|g| g.code).collect::<Vec<_>>(),
        [0x41, 0x8140, 0xE040]
    );
    assert!(font.glyph(0).is_none());
    // a record has a name before its codes, as in the other kinds
    point(drawn_from(&font, 0x8140).0, 2.0, 1.0);
    point(drawn_from(&font, 0xE040).0, 4.0, 0.0);
}

#[test]
fn unifont_1_1_and_bigfont_1_1_are_read() {
    let mut uni = unifont(
        &named("U", &[9, 2, 0, 0, 0, 0]),
        &programs(&[(65, &[0x20])]),
    );
    uni[21] = b'1';
    let font = ShxFont::parse(&uni).expect("unifont 1.1 is laid out as 1.0");
    point(drawn_from(&font, 65).0, 2.0, 0.0);
    let mut big = bigfont(
        &named("B", &[9, 2, 0, 0]),
        &[(0x81, 0x9F)],
        &programs(&[(0x8140, &[0x30])]),
    );
    big[21] = b'1';
    let font = ShxFont::parse(&big).expect("bigfont 1.1 is laid out as 1.0");
    point(drawn_from(&font, 0x8140).0, 3.0, 0.0);
}

#[test]
fn a_name_without_its_terminator_does_not_refuse_the_file() {
    // the name runs to the next zero byte, wherever it is: here the one that ends the next
    // record's empty name, so the shape runs that record's program
    let bytes = shapes(&[(1, b"AB".to_vec()), (2, named("", &[0x30, 0]))]);
    let font = ShxFont::parse(&bytes).expect("11 shipped fonts have such a record");
    point(drawn_from(&font, 2).0, 3.0, 0.0);
    point(drawn_from(&font, 1).0, 3.0, 0.0);
}

#[test]
fn a_file_cut_short_keeps_the_records_it_holds() {
    let full = shapes(&[
        (0, named("F", &[9, 2, 0, 0])),
        (65, named("A", &[0x20, 0x14, 0])),
        (66, named("B", &[0x30, 0x30, 0])),
    ]);
    // cut inside the last record: it reads as zeros past the end, the others are whole
    let font = ShxFont::parse(&full[..full.len() - 2]).expect("a truncated copy still loads");
    point(drawn_from(&font, 65).0, 2.0, 1.0);
    point(drawn_from(&font, 66).0, 3.0, 0.0);
    // a bigfont slot pointing past the end is passed over, the rest stays
    let mut big = bigfont(
        &named("B", &[9, 2, 0, 0]),
        &[(0x81, 0x9F)],
        &[
            (0x8140, named("", &[0x20, 0])),
            (0x8141, named("", &[0x30, 0])),
        ],
    );
    big.truncate(big.len() - 3);
    let font = ShxFont::parse(&big).expect("a truncated bigfont still loads");
    point(drawn_from(&font, 0x8140).0, 2.0, 0.0);
    assert!(font.glyph(0x8141).is_none());
}

#[test]
fn a_vendors_text_after_the_last_unifont_record_is_no_record() {
    let mut signed = unifont(
        &named("U", &[9, 2, 0, 0, 0, 0]),
        &programs(&[(65, &[0x20]), (66, &[0x30])]),
    );
    signed.extend_from_slice(b"Vendor Systems, a note after the font");
    let font = ShxFont::parse(&signed).expect("what follows the records is not one");
    assert_eq!(font.glyphs().count(), 2);
    point(drawn_from(&font, 66).0, 3.0, 0.0);
}

#[test]
fn a_long_glyph_does_not_refuse_the_file() {
    let mut long = vec![0];
    long.extend(vec![0x10; 60_000]);
    long.push(0);
    let font = ShxFont::parse(&shapes(&[(1, long), (2, named("", &[0x20, 0]))]))
        .expect("a record is as long as its 16-bit length says");
    assert_eq!(drawn_from(&font, 1).1, 60_000);
    point(drawn_from(&font, 2).0, 2.0, 0.0);
}

#[test]
fn a_bad_program_is_drawn_up_to_the_fault() {
    // a pop on nothing, a subshape the font lacks, code 15 and a fifth push end the glyph where
    // it stands: what was drawn before stays
    let stops: [&[u8]; 4] = [&[6], &[7, 0xC8], &[0x0F], &[5, 5, 5, 5, 5]];
    for stop in stops {
        let program = [&[0x40][..], stop, &[0x20]].concat();
        let (end, strokes) = drawn(&program);
        point(end, 4.0, 0.0);
        assert_eq!(strokes, 1, "{stop:?}");
    }
    // four positions are held, and all four come back
    point(drawn(&[5, 5, 5, 5, 0x10, 6, 6, 6, 6, 0x10]).0, 1.0, 0.0);
    // dividing by 0 leaves a scale of 0: the glyph goes on and nothing moves
    let (end, strokes) = drawn(&[0x30, 3, 0, 0x20]);
    point(end, 3.0, 0.0);
    assert_eq!(strokes, 2);
    // what stops a subshape stops its caller
    let font = shapes_of(&[(1, &[0x10, 7, 2, 0x20]), (2, &[0x20, 6, 0x40])]);
    point(drawn_from(&font, 1).0, 3.0, 0.0);
    // a shape calling itself ends there
    let font = shapes_of(&[(1, &[0x10, 7, 1, 0x20])]);
    point(drawn_from(&font, 1).0, 1.0, 0.0);
}

#[test]
fn a_shapes_file_is_read_straight_on_past_a_record() {
    // a cut operand takes the next record's bytes: 8 reads (5, 0), then 0x20 runs
    let font = ShxFont::parse(&shapes(&[
        (1, named("", &[8, 5])),
        (2, named("", &[0x20, 0])),
    ]))
    .unwrap();
    point(drawn_from(&font, 1).0, 7.0, 0.0);
    // a unifont's records stand apart: the cut operand reads zeros
    let font = ShxFont::parse(&unifont(
        &named("U", &[9, 2, 0, 0, 0, 0]),
        &[(1, named("", &[8, 5])), (2, named("", &[0x20, 0]))],
    ))
    .unwrap();
    point(drawn_from(&font, 1).0, 5.0, 0.0);
}

#[test]
fn a_subshape_starts_with_the_pen_down_and_its_scale_stays() {
    // the pen comes down at the start of a subshape, and stays as the subshape left it
    let font = shapes_of(&[(1, &[2, 0x20, 7, 2, 0x20]), (2, &[0x10])]);
    let s = font.strokes(1, false).unwrap();
    assert_eq!(
        s.strokes.iter().map(|k| k.pen_down).collect::<Vec<_>>(),
        [false, true, true]
    );
    // the scale a subshape leaves holds for its caller: 3 for the unit after it
    let font = shapes_of(&[(1, &[7, 2, 0x20]), (2, &[4, 3, 0x10])]);
    point(drawn_from(&font, 1).0, 9.0, 0.0);
}

#[test]
fn subshapes_nest_deeper_than_eight() {
    // glyph k draws a unit and calls glyph k + 1, twenty deep
    let list: Vec<(u16, Vec<u8>)> = (100..120u16)
        .map(|k| (k, vec![0x10, 7, (k + 1) as u8]))
        .chain([(120, vec![0x10])])
        .collect();
    let borrowed: Vec<(u16, &[u8])> = list.iter().map(|(k, v)| (*k, v.as_slice())).collect();
    point(drawn_from(&shapes_of(&borrowed), 100).0, 21.0, 0.0);
}

#[test]
fn fractional_arc_is_in_whole_degrees_both_ways_round() {
    // 55 to 95 degrees, radius 3: 11, (56, 28, 0, 3, 012) in the published notation
    let font = shapes_of(&[(1, &[0x0B, 56, 28, 0, 3, 0x12])]);
    let s = font.strokes(1, false).unwrap();
    let arc = s.strokes[0].arc.unwrap();
    close(arc.start_angle.to_degrees(), 55.0);
    close(arc.sweep.to_degrees(), 40.0);
    // clockwise the offsets run the other way: from 45 - 10 to 0 - 5 degrees
    let font = shapes_of(&[(1, &[0x0B, 56, 28, 0, 3, 0x92])]);
    let s = font.strokes(1, false).unwrap();
    let arc = s.strokes[0].arc.unwrap();
    close(arc.start_angle.to_degrees(), 35.0);
    close(arc.sweep.to_degrees(), -40.0);
    // an end behind the start goes the long way round: 68 on to 56
    let font = shapes_of(&[(1, &[0x0B, 128, 64, 0, 3, 0x11])]);
    let s = font.strokes(1, false).unwrap();
    let arc = s.strokes[0].arc.unwrap();
    close(arc.start_angle.to_degrees(), 68.0);
    close(arc.sweep.to_degrees(), 348.0);
}

#[test]
fn arcs_of_a_shapes_file_as_autocad_reads_them() {
    // the octant count is the low nibble: an 8 there takes no octant, so nothing is drawn
    let (end, strokes) = drawn(&[0x0A, 3, 0x18, 0x20]);
    point(end, 2.0, 0.0);
    assert_eq!(strokes, 1);
    // no radius draws nothing
    assert_eq!(drawn(&[0x0A, 0, 0x12, 0x20]).1, 1);
    // a whole turn ends exactly where it began
    assert_eq!(drawn(&[0x0A, 5, 0xA0]).0, [0.0, 0.0]);
    // with no chord a bulge arc reads no bulge: the 50 is a vector, 3 long up and right
    point(drawn(&[0x0C, 0, 0, 50, 0x20]).0, 5.0, 3.0);
}

#[test]
fn code_14_passes_the_next_command_as_a_shapes_file_does() {
    // of codes 3 and 4 it passes the code alone: the operand runs as a command
    point(drawn(&[14, 3, 0x40, 0x20]).0, 6.0, 0.0);
    point(drawn(&[14, 4, 0x40, 0x20]).0, 6.0, 0.0);
    // it does not pass an arc
    point(drawn(&[14, 12, 4, 4, 50, 0x20]).0, 6.0, 4.0);
    point(drawn(&[14, 10, 3, 0x04, 0x20]).0, -4.0, 0.0);
    // a series of displacements passed ends the glyph
    point(drawn(&[0x10, 14, 9, 1, 2, 3, 4, 0, 0, 0x40]).0, 1.0, 0.0);
}
