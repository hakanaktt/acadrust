//! A table style's text angle survives when the style is handled as rows
//! (hakanaktt/acadrust#1592): a row made from a turned cell style keeps the
//! angle, and a DWG save that rebuilds the cell styles from the rows writes it.

use std::f64::consts::FRAC_PI_2;
use std::io::Cursor;

use acadrust::objects::{ObjectType, TableStyle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion};

fn standard_mut(doc: &mut CadDocument) -> &mut TableStyle {
    doc.objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::TableStyle(style) if style.name == "Standard" => Some(style),
            _ => None,
        })
        .expect("the Standard table style")
}

fn data_angles(doc: &CadDocument) -> (f64, f64) {
    let style = doc
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::TableStyle(style) if style.name == "Standard" => Some(style),
            _ => None,
        })
        .expect("the Standard table style");
    let cell = style.cell_style("_DATA").expect("the _DATA cell style");
    (
        style.data_row_style.rotation,
        cell.cell_style.content_format.rotation,
    )
}

#[test]
fn a_row_style_keeps_the_text_angle_of_its_cell_style() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let style = standard_mut(&mut doc);
    style.ensure_cell_styles(|_| acadrust::Handle::NULL);
    let cell = style.cell_style_mut("_DATA").unwrap();
    cell.cell_style.content_format.rotation = FRAC_PI_2;
    let row = cell.cell_style.to_row_style();
    assert_eq!(row.rotation, FRAC_PI_2);
    // Edited through the rows: the cell styles are rebuilt on save.
    style.data_row_style = row;
    style.modern_style = None;
    style.modern_overrides.clear();

    let dwg = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    assert_eq!(data_angles(&back), (FRAC_PI_2, FRAC_PI_2), "DWG");
}
