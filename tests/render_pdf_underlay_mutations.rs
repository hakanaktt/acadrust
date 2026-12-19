//! A PDF underlay never makes the compiler panic, whatever its file holds:
//! every byte of small valid files is flipped, files are cut short and
//! their numbers are made huge. Files made to ask for endless work or
//! memory are drawn as far as the limits of the reader go and reported as
//! incomplete.
//!
//! With the `pdf-underlay` feature the same files also pass through the
//! `hayro-interpret` interpreter, unless the built-in reader ended them at a
//! limit: it must not panic or hang on them either.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Underlay, UnderlayDefinition};
use acadrust::objects::ObjectType;
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::CadDocument;

/// Whether the pages go through the interpreter of the `pdf-underlay`
/// feature after the built-in reader: every file of these tests is then
/// read by both.
const INTERPRETED: bool =
    cfg!(all(feature = "pdf-underlay", not(target_arch = "wasm32"), panic = "unwind"));

/// A file from object bodies: a classic cross-reference table and trailer.
fn pdf(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut file = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(file.len());
        file.extend(format!("{} 0 obj\n", index + 1).into_bytes());
        file.extend_from_slice(body);
        file.extend_from_slice(b"\nendobj\n");
    }
    let xref = file.len();
    file.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).into_bytes());
    for offset in offsets {
        file.extend(format!("{offset:010} 00000 n \n").into_bytes());
    }
    file.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).into_bytes());
    file
}

fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let mut body = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
    body.extend_from_slice(data);
    body.extend_from_slice(b"\nendstream");
    body
}

fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn files() -> Vec<Vec<u8>> {
    let page = |extra: &str| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R {extra} >>").into_bytes()
    };
    let head = |page: Vec<u8>| {
        vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            page,
        ]
    };
    // Paths, colours, a clip, curves of all three kinds and text.
    let mut plain = head(page(""));
    plain.push(stream(
        "",
        b"q 1 0 0 RG 2 w 10 10 m 40 10 l S 5 5 20 20 re W n 0 0 1 rg 0 0 m 30 0 l 30 30 l h 10 10 m 20 10 l 20 20 l h f* Q\n\
          0 0 m 1 2 3 4 5 6 c 7 8 9 10 v 11 12 13 14 y b BT (text) Tj ET [1 2] 0 d 0.5 0.5 0.5 0.5 k 0 0 9 9 re B",
    ));
    // Flate with a predictor, a form, an image XObject and an inline image.
    let mut packed = head(page("/Resources << /XObject << /F 5 0 R /I 6 0 R >> >>"));
    let rows: Vec<u8> = b"q 2 0 0 2 0 0 cm /F Do /I Do Q BI /W 2 /H 1 /BPC 8 /CS /G ID ab EI 0 0 m 9 9 l S "
        .chunks(8)
        .flat_map(|row| {
            let mut line = vec![0u8];
            line.extend_from_slice(row);
            line.resize(9, b' ');
            line
        })
        .collect();
    packed.push(stream("/Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 8 >>", &zlib(&rows)));
    packed.push(stream("/Subtype /Form /Matrix [1 0 0 1 5 5] /Resources << /XObject << /F 5 0 R >> >>", b"/F Do 0 0 m 3 3 l S"));
    packed.push(stream("/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceRGB", &[7; 12]));
    // Seven-bit filters and an object stream.
    let mut encoded = head(page(""));
    encoded.push(stream("/Filter [/ASCIIHexDecode /RunLengthDecode]", b"0C 31 30 20 31 30 20 6D 20 34 30 20 31 30 FE 20 02 6C 20 53 80>"));
    encoded.push(stream("/Type /ObjStm /N 1 /First 5", b"9 0  << /A [1 2 (s) <AB> /N#41 true null] >>"));
    encoded.push(stream("/Filter /LZWDecode", &[0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01]));
    encoded.push(stream("/Filter /ASCII85Decode", b"<~87cURD]i,\"Ebo80~>"));
    vec![pdf(&plain), pdf(&packed), pdf(&encoded)]
}

/// Compile a drawing whose underlay is `bytes`; only a panic fails.
fn draw(dir: &std::path::Path, bytes: &[u8]) -> usize {
    let scene = scene(dir, bytes);
    scene.strokes.len() + scene.fills.len() + scene.pictures.len()
}

fn scene(dir: &std::path::Path, bytes: &[u8]) -> Scene {
    std::fs::write(dir.join("sheet.pdf"), bytes).unwrap();
    let mut doc = CadDocument::new();
    let mut definition = UnderlayDefinition::pdf("sheet.pdf", "1");
    definition.handle = doc.allocate_handle();
    let handle = definition.handle;
    doc.objects.insert(handle, ObjectType::UnderlayDefinition(definition));
    let mut underlay = Underlay::pdf();
    underlay.definition_handle = handle;
    doc.add_entity(EntityType::Underlay(Box::new(underlay))).unwrap();
    let mut options = CompileOptions::default();
    options.resource_dirs.push(dir.to_path_buf());
    compile(&doc, &options)
}

/// A one-page file: `content`, the resources of the page and the objects
/// from number 5 on.
fn one_page(content: &[u8], resources: &str, extra: Vec<Vec<u8>>) -> Vec<u8> {
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << {resources} >> >>")
            .into_bytes(),
        stream("", content),
    ];
    objects.extend(extra);
    pdf(&objects)
}

/// The page was drawn as far as it went and is listed as incomplete.
fn incomplete(scene: &Scene) -> bool {
    scene.fallbacks.iter().any(|entry| entry.kind == "Underlay")
}

/// Each file asks for work or memory out of all proportion to its size. The
/// assertions are on what was drawn and reported, not on a clock: without
/// the limit the case does not come back at all, or takes gigabytes.
#[test]
fn files_made_to_exhaust_the_reader_end_at_its_limits() {
    let dir = std::env::temp_dir().join(format!("acadrust-pdf-hostile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    // Eight forms that draw the next one a thousand times each: 10^24 runs.
    let names: String = (0..8).map(|index| format!("/F{index} {} 0 R ", index + 5)).collect();
    let forms = (0..8)
        .map(|index| {
            let next = (index + 1).min(7);
            stream("/Subtype /Form /Filter /FlateDecode", &zlib(&format!("/F{next} Do ").repeat(1000).into_bytes()))
        })
        .collect();
    let mut content = b"0 0 m 9 9 l S ".to_vec();
    content.extend(b"/F0 Do ".repeat(1000));
    content.extend(b"0 0 m 5 5 l S");
    let bomb = one_page(&content, &format!("/XObject << {names} >>"), forms);
    assert!(bomb.len() < 64 << 10);
    let drawn = scene(&dir, &bomb);
    assert!(incomplete(&drawn), "the form bomb is reported");
    assert_eq!(drawn.strokes.len(), 2, "the line before the forms and the frame, not the line after them");

    // One picture of four megapixels placed forty times: sixteen fit.
    let side = 2048usize;
    let image = stream(
        &format!("/Subtype /Image /Width {side} /Height {side} /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /FlateDecode"),
        &zlib(&vec![7u8; side * side]),
    );
    let drawn = scene(&dir, &one_page(&b"/I Do ".repeat(40), "/XObject << /I 5 0 R >>", vec![image]));
    assert_eq!(drawn.pictures.len(), 16);
    assert!(incomplete(&drawn), "the pictures left out are reported");

    // A predictor whose row is 640 MB by the dictionary, over thirteen
    // bytes: they are read as they are.
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>".to_vec(),
        stream(
            "/Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 9999999 /Colors 32 /BitsPerComponent 16 >>",
            &zlib(b"0 0 m 9 9 l S"),
        ),
    ];
    let drawn = scene(&dir, &pdf(&objects));
    assert_eq!(drawn.strokes.len(), 2, "the line and the frame");
    if INTERPRETED {
        // The interpreter does not decode such a stream: the page is the
        // built-in reader's, and the drawing says so.
        assert!(incomplete(&drawn));
        assert_eq!(
            drawn.skipped.iter().map(|entry| entry.reason.as_str()).collect::<Vec<_>>(),
            ["pdf page was drawn by the built-in reader: pdf interpreter drew nothing of the page"]
        );
    } else {
        assert!(!incomplete(&drawn));
    }

    // Twenty thousand streams without a length or an end, each of which
    // was searched to the end of the file.
    objects.truncate(3);
    objects.push(stream("", b"0 0 m 9 9 l S"));
    let mut file = pdf(&objects);
    for number in 5..20_005 {
        file.extend(format!("{number} 0 obj << /Length 9 >> stream\n").into_bytes());
    }
    let drawn = scene(&dir, &file);
    assert_eq!(drawn.strokes.len(), 2, "the line and the frame");

    // Moves without a line: more subpaths than the point budget.
    let mut moves = b"0 0 m 9 9 l S ".to_vec();
    moves.extend(b"0 0 m\n".repeat(2_001_000));
    moves.extend(b"0 0 m 5 5 l S");
    let drawn = scene(&dir, &one_page(&moves, "", Vec::new()));
    assert!(incomplete(&drawn), "the moves are counted");
    assert_eq!(drawn.strokes.len(), 2);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sound_files_draw_and_mutated_files_never_panic() {
    let dir = std::env::temp_dir().join(format!("acadrust-pdf-mutations-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (index, file) in files().iter().enumerate() {
        assert!(draw(&dir, file) > 1, "sound file {index} draws nothing but its frame");
        // The deterministic stand-in for a fuzz corpus.
        for at in 0..file.len() {
            for flip in [0x01u8, 0x80, 0xFF] {
                let mut mutated = file.clone();
                mutated[at] ^= flip;
                draw(&dir, &mutated);
            }
        }
        for cut in (0..file.len()).step_by(7) {
            draw(&dir, &file[..cut]);
        }
        // Every digit turned into a nine: huge counts, lengths and sizes.
        let nines: Vec<u8> = file.iter().map(|byte| if byte.is_ascii_digit() { b'9' } else { *byte }).collect();
        draw(&dir, &nines);
    }
    for hostile in [
        b"[".repeat(100_000),
        b"<<".repeat(100_000),
        b"(".repeat(100_000),
        b"1 0 obj << /Length 1 0 R >> stream".to_vec(),
        b"1 0 obj << /Type /Catalog /Pages 1 0 R /Kids [1 0 R 1 0 R] >> endobj trailer << /Root 1 0 R >>".to_vec(),
        Vec::new(),
    ] {
        draw(&dir, &hostile);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
