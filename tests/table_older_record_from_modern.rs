//! What a table of an R2010+ DWG has of its own must reach the older record, which a DXF of any version and a DWG
//! before R2010 hold: the margins (in the table's base cell style), whether it has a title and a header (the kind of
//! each row, its style number: 1, 2, 3 for data), the text heights of the three kinds of rows (in the rows' styles),
//! and the turn of a cell's text and the scale and automatic fit of its block (in the cell's content).
//!
//! The values are those of tables AutoCAD 2025 saved as a DWG and as a DXF (`93 7340056`, `40 0.5`, `41 0.4`,
//! `140 2.0` three times, `145 1.570796`, `174 1`, `144 1.109091`; `280 1`, `281 1` for data rows only).

use acadrust::entities::table::{CellContent, CellStyle, CellStylePropertyFlags as P};
use acadrust::entities::{EntityType, Table};
use acadrust::tables::{BlockRecord, TextStyle};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::f64::consts::FRAC_PI_2;
use std::io::Cursor;

const SCALE: f64 = 1.109_090_909_090_909;

fn heights(kinds: [i32; 3]) -> Table {
    let mut table = Table::new(Vector3::new(10.0, 50.0, 0.0), 3, 2);
    table.set_uniform_row_height(6.0);
    table.set_uniform_column_width(20.0);
    for (row, kind) in table.rows.iter_mut().zip(kinds) {
        row.style_id = kind;
        row.style = Some(CellStyle {
            override_flags: P::TEXT_HEIGHT.bits() as i32,
            text_height: 2.0 + f64::from(kind),
            ..Default::default()
        });
    }
    let margins = P::MARGIN_LEFT | P::MARGIN_TOP | P::MARGIN_RIGHT | P::MARGIN_BOTTOM;
    table.base_style = Some(CellStyle {
        override_flags: margins.bits() as i32,
        margin_override_flags: 1,
        margin_left: 0.5,
        margin_top: 0.4,
        margin_right: 0.5,
        margin_bottom: 0.4,
        ..Default::default()
    });
    table
}

/// A table as an AC1032 DWG holds it, saved to one and read again.
fn from_modern_dwg(kinds: [i32; 3]) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut block = BlockRecord::new("Nut");
    block.handle = doc.allocate_handle();
    let nut = block.handle;
    doc.block_records.add(block).unwrap();
    let mut style = TextStyle::new("Roman");
    style.handle = doc.allocate_handle();
    let roman = style.handle;
    doc.text_styles.add(style).unwrap();
    let mut table = heights(kinds);
    table.set_cell_text(2, 0, "turned");
    let content = &mut table.rows[2].cells[0].contents[0];
    content.rotation = FRAC_PI_2;
    content.text_style_handle = Some(roman);
    content.format_override_flags |= (P::ROTATION | P::TEXT_STYLE).bits() as i32;
    let cell = &mut table.rows[2].cells[1];
    *cell = acadrust::entities::TableCell::block(nut);
    cell.contents[0] = CellContent {
        scale: SCALE,
        format_override_flags: (P::AUTO_SCALE | P::BLOCK_SCALE).bits() as i32,
        format_property_flags: P::AUTO_SCALE.bits() as i32,
        ..cell.contents[0].clone()
    };
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    through_dwg(&doc)
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

/// The table after a DXF, and after an R2007 DWG.
fn older_forms(kinds: [i32; 3]) -> [(&'static str, Table); 2] {
    let doc = from_modern_dwg(kinds);
    let dxf = through_dxf(&doc);
    let mut older = doc.clone();
    older.version = DxfVersion::AC1021;
    let dwg = through_dwg(&older);
    [("DXF", dxf), ("R2007 DWG", dwg)].map(|(name, doc)| {
        let table = doc.entities().find_map(|e| match e {
            EntityType::Table(t) => Some((**t).clone()),
            _ => None,
        });
        (name, table.expect("the table"))
    })
}

#[test]
fn the_tables_margins_are_kept() {
    for (form, table) in older_forms([1, 2, 3]) {
        let own = table.legacy_style_override.expect(form);
        assert_eq!(own.horizontal_cell_margin, Some(0.5), "{form}");
        assert_eq!(own.vertical_cell_margin, Some(0.4), "{form}");
    }
}

#[test]
fn the_text_heights_of_the_rows_are_kept() {
    for (form, table) in older_forms([1, 2, 3]) {
        let own = table.legacy_style_override.expect(form);
        assert_eq!(own.flags & 0x70_0000, 0x70_0000, "{form}");
        assert_eq!(own.row_heights, [3.0, 4.0, 5.0], "{form}");
    }
}

#[test]
fn a_table_of_data_rows_has_no_title_and_no_header() {
    for (form, table) in older_forms([3, 3, 3]) {
        let own = table.legacy_style_override.expect(form);
        assert_eq!(own.flags & 3, 3, "{form}: title and header suppressed");
        assert_eq!(own.row_heights, [5.0], "{form}");
    }
    for (form, table) in older_forms([1, 2, 3]) {
        let flags = table.legacy_style_override.map_or(0, |own| own.flags);
        assert_eq!(flags & 3, 0, "{form}: it has both");
    }
}

#[test]
fn a_cells_turn_is_kept() {
    for (form, table) in older_forms([1, 2, 3]) {
        let turn = table.rows[2].cells[0].rotation;
        assert!((turn - FRAC_PI_2).abs() < 1e-9, "{form}: turned by {turn}");
    }
}

/// `91` with bit 16, and `7` with the name.
#[test]
fn a_cells_text_style_is_named_in_a_dxf() {
    let bytes = DxfWriter::new(&from_modern_dwg([1, 2, 3]))
        .write_to_vec()
        .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    // not the class of that name in the CLASSES section
    let table = lines
        .windows(2)
        .position(|pair| pair == ["100", "AcDbTable"])
        .expect("the table's section");
    let named = lines[table..]
        .windows(2)
        .take_while(|pair| pair[0] != "ENDSEC")
        .any(|pair| pair[0] == "7" && pair[1] == "Roman");
    assert!(named, "the cell's own text style is not named");
}

#[test]
fn a_blocks_scale_and_fit_are_kept() {
    for (form, table) in older_forms([1, 2, 3]) {
        let cell = &table.rows[2].cells[1];
        assert!(cell.auto_fit, "{form}: fitted to the cell");
        let scale = cell.block_scale;
        assert!((scale - SCALE).abs() < 1e-9, "{form}: scale {scale}");
    }
}

/// A table that has nothing of its own gets no older record.
#[test]
fn a_plain_table_has_none() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let table = Table::new(Vector3::ZERO, 2, 2);
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    let back = through_dxf(&doc);
    let own = back.entities().find_map(|e| match e {
        EntityType::Table(t) => t.legacy_style_override.clone(),
        _ => None,
    });
    assert_eq!(own.map_or(0, |own| own.flags), 0);
}
