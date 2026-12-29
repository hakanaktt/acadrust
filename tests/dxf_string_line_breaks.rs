//! A line feed or carriage return inside a string value survives a DXF round trip. AutoCAD writes
//! them in ASCII DXF with the caret convention (`^J`, `^M`; ACadSharp's `sample_AC1032_ascii.dxf`
//! has `this is a Mtext^Jwith multiple lines in it`) and as raw bytes in binary DXF
//! (`sample_AC1032_binary.dxf`), and the DXF reader decodes `^J`/`^M` back. The writers replaced
//! them with the MText paragraph code `\P` instead, which changes the stored text (MTEXT, TOLERANCE
//! and any other string that holds a line break).

use std::io::Cursor;

use acadrust::entities::{EntityType, MText, Tolerance};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

const MTEXT: &str = "this is a Mtext\nwith multiple lines in it";
const TOLERANCE: &str = "{\\Fgdt;j}%%v\n{\\Fgdt;d}%%v\r.5";

fn drawing() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut mtext = MText::new();
    mtext.value = MTEXT.to_string();
    mtext.insertion_point = Vector3::new(1.0, 1.0, 0.0);
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let mut tolerance = Tolerance::new();
    tolerance.text = TOLERANCE.to_string();
    doc.add_entity(EntityType::Tolerance(Box::new(tolerance))).unwrap();
    doc
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn texts(doc: &CadDocument) -> (String, String) {
    let mtext = doc
        .entities()
        .find_map(|entity| match entity {
            EntityType::MText(mtext) => Some(mtext.value.clone()),
            _ => None,
        })
        .expect("the MTEXT comes back");
    let tolerance = doc
        .entities()
        .find_map(|entity| match entity {
            EntityType::Tolerance(tolerance) => Some(tolerance.text.clone()),
            _ => None,
        })
        .expect("the TOLERANCE comes back");
    (mtext, tolerance)
}

#[test]
fn line_breaks_survive_an_ascii_dxf_round_trip() {
    let doc = drawing();
    let back = read(DxfWriter::new(&doc).write_to_vec().unwrap());
    assert_eq!(texts(&back), (MTEXT.to_string(), TOLERANCE.to_string()));
}

#[test]
fn line_breaks_survive_a_binary_dxf_round_trip() {
    let doc = drawing();
    let back = read(DxfWriter::new_binary(&doc).write_to_vec().unwrap());
    assert_eq!(texts(&back), (MTEXT.to_string(), TOLERANCE.to_string()));
}

#[test]
fn the_ascii_writer_uses_the_caret_convention() {
    let text = String::from_utf8(DxfWriter::new(&drawing()).write_to_vec().unwrap()).unwrap();
    assert!(text.contains("this is a Mtext^Jwith multiple lines in it"));
    assert!(text.contains("%%v^J{\\Fgdt;d}%%v^M.5"));
    assert!(!text.contains("this is a Mtext\\Pwith"));
}

#[test]
fn a_paragraph_code_already_in_the_text_is_kept() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut mtext = MText::new();
    mtext.value = "one\\Ptwo".to_string();
    doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let back = read(DxfWriter::new(&doc).write_to_vec().unwrap());
    let value = back
        .entities()
        .find_map(|entity| match entity {
            EntityType::MText(mtext) => Some(mtext.value.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(value, "one\\Ptwo");
}
