//! A DWG or DXF table carries an anonymous `*T` block holding the picture as
//! AutoCAD shows it: merged cells, borders, per-cell text height and
//! alignment. The renderer draws that block, as it does for a DIMENSION,
//! instead of laying the table out again from its cells.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Line, Table};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::BlockRecord;
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// The end points of every stroke of a table at (100, 100) whose block holds
/// one line from its origin to `end`.
fn stroke_ends(direction: Vector3, end: (f64, f64)) -> Vec<((f64, f64), (f64, f64))> {
    let mut doc = CadDocument::new();
    let mut record = BlockRecord::new("*T1");
    record.handle = doc.allocate_handle();
    let block = record.handle;
    doc.block_records.add(record).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, end.0, end.1, 0.0);
    line.common.owner_handle = block;
    doc.add_entity(EntityType::Line(line)).unwrap();

    let mut table = Table::new(Vector3::new(100.0, 100.0, 0.0), 2, 2);
    table.horizontal_direction = direction;
    table.block_record_handle = Some(block);
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    let round = |v: f64| (v * 1e6).round() / 1e6;
    compile(&doc, &CompileOptions::default())
        .strokes
        .iter()
        .map(|s| {
            let (a, b) = (s.points[0], s.points[s.points.len() - 1]);
            ((round(a.x), round(a.y)), (round(b.x), round(b.y)))
        })
        .collect()
}

#[test]
fn a_table_draws_the_picture_in_its_block() {
    assert_eq!(stroke_ends(Vector3::new(1.0, 0.0, 0.0), (20.0, -10.0)), vec![((100.0, 100.0), (120.0, 90.0))]);
}

/// A turned table's block is saved already turned (BricsCAD V27: a table
/// turned 90° stores its lines along +Y), so it is not turned again.
#[test]
fn a_turned_table_draws_its_turned_picture_once() {
    assert_eq!(stroke_ends(Vector3::new(0.0, 1.0, 0.0), (10.0, 20.0)), vec![((100.0, 100.0), (110.0, 120.0))]);
}
