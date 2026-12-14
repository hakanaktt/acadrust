//! Shape-file styles that share a name must all survive a DWG round trip. A host drawing records each
//! xref's shape fonts as `SHAPE|REF`, so several of them under one name are ordinary.

use std::io::Cursor;

use acadrust::tables::TextStyle;
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter};

const FONTS: [&str; 3] = ["first.shx", "second.shx", "third.shx"];

fn shape_styles() -> (CadDocument, Vec<Handle>) {
    let mut document = CadDocument::new();
    let handles = FONTS
        .iter()
        .map(|font| {
            let mut style = TextStyle::new("SHAPE|REF");
            style.font_file = (*font).into();
            style.is_shape_file = true;
            style.handle = document.allocate_handle();
            let handle = style.handle;
            document.text_styles.add_allow_duplicate(style);
            handle
        })
        .collect();
    (document, handles)
}

/// Each shape style's handle and font: linetypes find their shapes by the handle.
fn shape_fonts(document: &CadDocument) -> Vec<(Handle, String)> {
    let mut fonts: Vec<_> = document
        .text_styles
        .iter()
        .filter(|style| style.is_shape_file)
        .map(|style| (style.handle, style.font_file.clone()))
        .collect();
    fonts.sort_by_key(|font| font.0.value());
    fonts
}

fn expected(handles: &[Handle]) -> Vec<(Handle, String)> {
    handles
        .iter()
        .zip(FONTS)
        .map(|(handle, font)| (*handle, font.to_string()))
        .collect()
}

#[test]
fn shape_styles_of_one_name_all_survive_a_dwg_round_trip() {
    let (document, handles) = shape_styles();
    let bytes = DwgWriter::write_to_vec(&document).unwrap();
    let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(shape_fonts(&read), expected(&handles));
}
