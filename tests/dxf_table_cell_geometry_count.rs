//! A table cell's geometry count (group 92 in a TABLECONTENT cell) is a
//! claim about the geometries that follow, not a promise. A huge count must
//! not make the reader ask for memory in proportion to it: the reader keeps
//! the geometries the file holds.

use std::io::Cursor;

use acadrust::objects::ObjectType;
use acadrust::DxfReader;

fn dxf(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut text = String::new();
    for (code, value) in pairs {
        text.push_str(code);
        text.push('\n');
        text.push_str(value);
        text.push('\n');
    }
    text.into_bytes()
}

/// A drawing with one TABLECONTENT object: one row, one cell that declares
/// `count` geometries and holds one.
fn table_content_file(count: &str) -> Vec<u8> {
    dxf(&[
        ("0", "SECTION"),
        ("2", "OBJECTS"),
        ("0", "TABLECONTENT"),
        ("5", "2A"),
        ("100", "AcDbLinkedData"),
        ("1", ""),
        ("300", ""),
        ("100", "AcDbLinkedTableData"),
        ("90", "0"),
        ("91", "1"),
        ("301", "ROW"),
        ("1", "LINKEDTABLEDATAROW_BEGIN"),
        ("300", "CELL"),
        ("1", "TABLECELL_BEGIN"),
        ("90", "0"),
        ("91", "0"),
        ("92", count),
        ("10", "1.5"),
        ("20", "2.5"),
        ("30", "0.0"),
        ("309", "TABLECELL_END"),
        ("309", "LINKEDTABLEDATAROW_END"),
        ("0", "ENDSEC"),
        ("0", "EOF"),
    ])
}

/// The x of each geometry's top-left distance in the one cell.
fn geometry_xs(count: &str) -> Vec<f64> {
    let document = DxfReader::from_reader(Cursor::new(table_content_file(count)))
        .unwrap()
        .read()
        .unwrap();
    let table = document
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::TableContent(table) => Some(table),
            _ => None,
        })
        .expect("the table content is read");
    table.rows[0].cells[0]
        .geometries
        .iter()
        .map(|geometry| geometry.distance_to_top_left.x)
        .collect()
}

#[test]
fn the_largest_geometry_count_keeps_the_geometry_present() {
    assert_eq!(geometry_xs("2147483647"), vec![1.5]);
}

#[test]
fn a_matching_geometry_count_keeps_the_geometry_present() {
    assert_eq!(geometry_xs("1"), vec![1.5]);
}
