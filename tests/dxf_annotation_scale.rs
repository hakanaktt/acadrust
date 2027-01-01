//! The annotation scale of a drawing is in its variable dictionary. A DXF
//! without `$CANNOSCALE` is read with that scale, as a DWG is.

use std::io::Cursor;

use acadrust::objects::{ObjectType, Scale};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

fn document() -> CadDocument {
    let mut document = CadDocument::with_version(DxfVersion::AC1032);
    let mut scale = Scale::new("1:50", 1.0, 50.0);
    scale.handle = document.allocate_handle();
    document
        .objects
        .insert(scale.handle, ObjectType::Scale(scale));
    assert!(document.set_drawing_variable("CANNOSCALE", "1:50"));
    document
}

fn read_dxf(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF")
}

fn assert_scale(document: &CadDocument, name: &str, value: f64) {
    assert_eq!(document.header.current_annotation_scale, name);
    assert_eq!(document.header.annotation_scale_value, value);
}

#[test]
fn a_dxf_takes_the_scale_from_the_variable_dictionary() {
    let bytes = DxfWriter::new(&document())
        .write_to_vec()
        .expect("write DXF");
    assert_scale(&read_dxf(bytes), "1:50", 0.02);
}

#[test]
fn a_dwg_takes_the_scale_from_the_variable_dictionary() {
    let bytes = DwgWriter::write_to_vec(&document()).expect("write DWG");
    let read = DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG");
    assert_scale(&read, "1:50", 0.02);
}

/// A header that says the scale itself is believed.
#[test]
fn a_dxf_header_with_cannoscale_wins() {
    let bytes = DxfWriter::new(&document())
        .write_to_vec()
        .expect("write DXF");
    let text = String::from_utf8(bytes).expect("ASCII DXF");
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let marker = format!("$ACADVER{end}");
    let at = text.find(&marker).expect("$ACADVER");
    let at = text[..at].rfind(&format!("  9{end}")).expect("group 9");
    let given = format!(
        "  9{end}$CANNOSCALE{end}  1{end}1:1{end}  9{end}$CANNOSCALEVALUE{end} 40{end}1.0{end}"
    );
    let text = format!("{}{given}{}", &text[..at], &text[at..]);
    assert_scale(&read_dxf(text.into_bytes()), "1:1", 1.0);
}
