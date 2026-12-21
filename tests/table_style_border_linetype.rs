//! A table style row keeps the linetype of its borders.
//!
//! The Table Style dialog's Borders tab sets a linetype for the borders of a cell style. It lives in the grid
//! format of the R2010+ cell style; a style handled as rows (`to_row_style`, which the writer makes the cell
//! styles from) lost it.

use std::io::Cursor;

use acadrust::objects::ObjectType;
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DwgReader, DwgWriter};

fn save_and_read(document: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(document).expect("write DWG");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

fn data_style(document: &mut CadDocument) -> &mut acadrust::objects::TableStyle {
    document
        .objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::TableStyle(style) if style.name == "Standard" => Some(style.as_mut()),
            _ => None,
        })
        .expect("Standard table style")
}

fn data_top_linetype(document: &CadDocument) -> acadrust::types::Handle {
    document
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::TableStyle(style) if style.name == "Standard" => Some(style),
            _ => None,
        })
        .and_then(|style| style.modern_overrides.iter().find(|(_, s)| s.name == "_DATA"))
        .and_then(|(_, s)| s.cell_style.borders.iter().find(|g| g.index_mask == 1))
        .map(|grid| grid.line_type)
        .expect("_DATA top border")
}

#[test]
fn row_style_built_from_a_cell_style_keeps_the_border_linetype() {
    // read from a file, as a style of AutoCAD's is: its cell styles are there
    let mut document = save_and_read(&CadDocument::with_version(DxfVersion::AC1032));
    let linetype = document
        .line_types
        .iter()
        .find(|l| l.name.eq_ignore_ascii_case("Continuous"))
        .expect("Continuous linetype")
        .handle;
    let style = data_style(&mut document);
    let mut cell = style
        .modern_overrides
        .iter()
        .find(|(_, s)| s.name == "_DATA")
        .map(|(_, s)| s.clone())
        .expect("_DATA cell style");

    for grid in &mut cell.cell_style.borders {
        grid.line_type = linetype;
    }

    // edited through the rows: the cell styles are made again from them
    style.data_row_style = cell.cell_style.to_row_style();
    style.modern_style = None;
    style.modern_overrides.clear();

    let back = save_and_read(&document);
    assert_eq!(
        data_top_linetype(&back),
        linetype,
        "the linetype of the data row's borders is lost"
    );
}
