//! A style named `REF|name` belongs to an external reference: a name with a
//! bar is valid on no other record. The mark stays when the record names no
//! block, as the shape-file styles of a reference that is gone do.

use std::io::Cursor;

use acadrust::tables::TextStyle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

const NAME: &str = "REF|shapes";

fn document(version: DxfVersion, shape_file: bool) -> CadDocument {
    let mut document = CadDocument::with_version(version);
    let mut style = TextStyle::new(NAME);
    style.font_file = "ltypeshp.shx".into();
    style.is_shape_file = shape_file;
    style.xref_dependent = true;
    style.handle = document.allocate_handle();
    document.text_styles.add_allow_duplicate(style);
    document
}

fn marked(document: &CadDocument) -> bool {
    document
        .text_styles
        .iter()
        .find(|style| style.name == NAME)
        .expect("the style")
        .xref_dependent
}

fn through_dwg(document: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(document).expect("write DWG");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

const VERSIONS: [DxfVersion; 6] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

#[test]
fn a_dwg_keeps_the_mark_of_a_shape_file_style_without_its_block() {
    for version in VERSIONS {
        assert!(marked(&through_dwg(&document(version, true))), "{version:?}");
    }
}

#[test]
fn a_dwg_keeps_the_mark_of_a_named_style_without_its_block() {
    for version in VERSIONS {
        assert!(marked(&through_dwg(&document(version, false))), "{version:?}");
    }
}

#[test]
fn a_dxf_keeps_the_mark() {
    // A DXF writes a shape-file style without its name.
    let bytes = DxfWriter::new(&document(DxfVersion::AC1032, false))
        .write_to_vec()
        .expect("write DXF");
    let read = DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF");
    assert!(marked(&read));
}
