//! A table style row keeps the text angle of its cell style.
//!
//! AutoCAD's "Text angle" of a table style lives in the content format of the
//! R2010+ cell style. A style edited through its rows (the model older formats
//! use, and the one the writer rebuilds the cell styles from) lost the angle.

use std::io::Cursor;

use acadrust::objects::ObjectType;
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DwgReader, DwgWriter};

fn standard(document: &mut CadDocument) -> &mut acadrust::objects::TableStyle {
    document
        .objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::TableStyle(style) if style.name == "Standard" => Some(style.as_mut()),
            _ => None,
        })
        .expect("Standard table style")
}

fn data_angle(document: &CadDocument) -> f64 {
    document
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::TableStyle(style) if style.name == "Standard" => Some(style),
            _ => None,
        })
        .and_then(|style| style.modern_overrides.iter().find(|(_, s)| s.name == "_DATA"))
        .map(|(_, s)| s.cell_style.content_format.rotation)
        .expect("_DATA cell style")
}

fn save_and_read(document: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(document).expect("write DWG");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

#[test]
fn row_style_built_from_a_rotated_cell_style_keeps_the_angle() {
    // read from a file, as a style of AutoCAD's is: its cell styles are there
    let mut document = save_and_read(&CadDocument::with_version(DxfVersion::AC1032));
    let angle = std::f64::consts::FRAC_PI_2;
    let style = standard(&mut document);

    // the cell style a user turned by 90 degrees, as AutoCAD stores it
    let mut turned = style
        .modern_overrides
        .iter()
        .find(|(_, s)| s.name == "_DATA")
        .map(|(_, s)| s.clone())
        .expect("_DATA cell style");
    turned.cell_style.content_format.rotation = angle;

    // edited through the rows: the cell styles are made again from them
    style.data_row_style = turned.cell_style.to_row_style();
    style.modern_style = None;
    style.modern_overrides.clear();

    let back = save_and_read(&document);
    assert!(
        (data_angle(&back) - angle).abs() < 1e-9,
        "the text angle of the data row is lost: {}",
        data_angle(&back)
    );
}
