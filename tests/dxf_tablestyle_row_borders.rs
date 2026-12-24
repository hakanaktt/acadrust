//! A table style's title, header and data rows read from DXF take what the DXF record cannot hold
//! from the R2010+ cell styles (`ACAD_ROUNDTRIP_2008_TABLESTYLE_CELLSTYLEMAP`): each border's
//! double-line spacing and border type. The DWG reader fills the rows from the cell styles, so the
//! same drawing read from DWG and from DXF gave different rows: ACadSharp's `sample_AC1032.dwg` has
//! a double-line spacing of 0.045 on every border of the Standard style, `sample_AC1032_ascii.dxf`
//! read as 0.0.

use std::io::Cursor;

use acadrust::objects::{ObjectType, RowCellStyle, TableBorderType, TableStyle};
use acadrust::types::Color;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

fn standard(doc: &CadDocument) -> &TableStyle {
    doc.objects
        .values()
        .find_map(|object| match object {
            ObjectType::TableStyle(style) if style.name == "Standard" => Some(style),
            _ => None,
        })
        .expect("the Standard table style")
}

/// A drawing whose Standard table style has double borders, 0.045 apart, in every row cell style.
fn drawing() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let style = doc
        .objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::TableStyle(style) if style.name == "Standard" => Some(style),
            _ => None,
        })
        .unwrap();
    style.ensure_cell_styles(|_| acadrust::Handle::NULL);
    for name in ["_TITLE", "_HEADER", "_DATA"] {
        let cell = style.cell_style_mut(name).unwrap();
        for grid in &mut cell.cell_style.borders {
            grid.border.double_line_spacing = 0.045;
            grid.border.border_type = TableBorderType::Double;
        }
    }
    style.sync_rows_from_cell_styles();
    doc
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn borders(row: &RowCellStyle) -> Vec<(f64, TableBorderType)> {
    [
        &row.top_border,
        &row.horizontal_inside_border,
        &row.bottom_border,
        &row.left_border,
        &row.vertical_inside_border,
        &row.right_border,
    ]
    .into_iter()
    .map(|border| (border.double_line_spacing, border.border_type))
    .collect()
}

fn rows(style: &TableStyle) -> [Vec<(f64, TableBorderType)>; 3] {
    [
        borders(&style.title_row_style),
        borders(&style.header_row_style),
        borders(&style.data_row_style),
    ]
}

#[test]
fn row_borders_read_from_dxf_take_the_cell_style_spacing_and_type() {
    let back = through_dxf(&drawing());
    for (row, name) in rows(standard(&back))
        .iter()
        .zip(["title", "header", "data"])
    {
        for (spacing, kind) in row {
            assert_eq!(*spacing, 0.045, "{name} row double-line spacing");
            assert_eq!(*kind, TableBorderType::Double, "{name} row border type");
        }
    }
}

#[test]
fn dxf_and_dwg_give_the_same_row_borders() {
    let doc = drawing();
    assert_eq!(
        rows(standard(&through_dxf(&doc))),
        rows(standard(&through_dwg(&doc)))
    );
}

#[test]
fn a_row_without_a_fill_has_no_colour_for_it() {
    let mut doc = drawing();
    let style = doc.objects.values_mut().find_map(|object| match object {
        ObjectType::TableStyle(style) => Some(style),
        _ => None,
    });
    let style = style.unwrap();
    *style = Box::new(TableStyle {
        handle: style.handle,
        owner_handle: style.owner_handle,
        ..TableStyle::new("Standard")
    });
    style.data_row_style.fill_color = Color::None;
    assert_eq!(
        standard(&through_dxf(&doc)).data_row_style.fill_color,
        Color::None
    );
}
