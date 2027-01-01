//! A table's own flow direction ("Up" in the palette, `FlowDirection` of the
//! table). From R2010 on a DWG keeps it in the table's base cell style: the
//! direction bit of its property flags, with the same bit of its override
//! flags. The older override record, which a DXF writes as group 70 under
//! flag 4 of group 93, is not there.

use std::io::Cursor;

use acadrust::entities::table::{CellStyle, CellStylePropertyFlags};
use acadrust::entities::{Entity, EntityType, Table};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

/// A table of three rows, turned as AutoCAD 2025 saves one in an AC1032 DWG.
fn turned() -> Table {
    let direction = CellStylePropertyFlags::FLOW_DIRECTION_BOTTOM_TO_TOP;
    let mut table = Table::new(Vector3::new(10.0, 50.0, 0.0), 3, 2);
    table.set_uniform_row_height(4.0);
    table.set_uniform_column_width(20.0);
    table.set_cell_text(0, 0, "Title");
    table.base_style = Some(CellStyle {
        property_flags: direction,
        override_flags: direction.bits() as i32,
        ..Default::default()
    });
    table
}

fn document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    doc.add_entity(EntityType::Table(Box::new(turned()))).unwrap();
    doc
}

fn table(doc: &CadDocument) -> &Table {
    doc.entities()
        .find_map(|entity| match entity {
            EntityType::Table(table) => Some(table.as_ref()),
            _ => None,
        })
        .expect("table")
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn a_table_turned_in_its_base_style_flows_up() {
    let table = turned();
    assert!(table.rows_flow_up());
    // the insertion point is its lower left corner
    let bounds = table.bounding_box();
    assert_eq!((bounds.min.y, bounds.max.y), (50.0, 62.0));
}

#[test]
fn a_turned_table_read_from_a_modern_dwg_flows_up() {
    let back = through_dwg(&document(DxfVersion::AC1032));
    assert!(table(&back).rows_flow_up());
}

#[test]
fn a_turned_table_keeps_its_direction_in_dxf() {
    let doc = through_dwg(&document(DxfVersion::AC1032));
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    let own = table(&back).legacy_style_override.as_ref();
    assert_eq!(own.and_then(|own| own.flow_direction), Some(1));
    assert!(table(&back).rows_flow_up());
}

#[test]
fn a_turned_table_keeps_its_direction_in_an_older_dwg() {
    let mut doc = through_dwg(&document(DxfVersion::AC1032));
    doc.version = DxfVersion::AC1021;
    assert!(table(&through_dwg(&doc)).rows_flow_up());
}

#[test]
fn a_table_without_its_own_direction_flows_down() {
    let mut table = turned();
    table.base_style = Some(CellStyle::default());
    assert!(!table.rows_flow_up());
}
