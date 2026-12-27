//! The on/off values an ACAD_TABLE keeps in integer groups of a DXF: the title
//! and header rows it turns off (280, 281), the rows with no background (283)
//! and the hidden borders of its TABLECONTENT (93).

use std::io::Cursor;

use acadrust::entities::table::{CellEdgeFlags, LegacyTableStyleOverride};
use acadrust::entities::{CellStyle, EntityType, Table};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

fn read(dxf: Vec<u8>) -> Table {
    let doc = DxfReader::from_reader(Cursor::new(dxf))
        .expect("open dxf")
        .read()
        .expect("read dxf");
    let table = doc.entities().find_map(|entity| match entity {
        EntityType::Table(table) => Some((**table).clone()),
        _ => None,
    });
    table.expect("the table")
}

/// `table` written in both encodings and read back.
fn round_trips(table: Table, version: DxfVersion) -> [Table; 2] {
    let mut doc = CadDocument::with_version(version);
    doc.add_entity(EntityType::Table(Box::new(table)))
        .expect("add the table");
    [false, true].map(|binary| {
        let mut writer = DxfWriter::new(&doc);
        writer.set_binary(binary);
        read(writer.write_to_vec().expect("write dxf"))
    })
}

/// One cell; the table's own flags say 0x1 title, 0x2 header, 0x100 to 0x400
/// the background of the title, header and data rows.
const DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n0\nACAD_TABLE\n5\n100\n100\nAcDbEntity\n8\n0\n\
100\nAcDbBlockReference\n10\n0\n20\n0\n30\n0\n100\nAcDbTable\n280\n0\n\
11\n1\n21\n0\n31\n0\n90\n0\n91\n1\n92\n1\n93\n1795\n94\n0\n95\n0\n96\n0\n\
280\n0\n281\n1\n283\n1\n283\n0\n283\n1\n141\n0.4\n142\n2\n\
171\n1\n172\n0\n173\n0\n174\n0\n175\n1\n176\n1\n91\n0\n178\n0\n145\n0\n1\nx\n\
0\nENDSEC\n0\nEOF\n";

#[test]
fn a_tables_own_flags_are_read() {
    let own = read(DXF.into())
        .legacy_style_override
        .expect("the table's own style");
    // The 280 before the flags is the version of the record.
    assert_eq!(own.title_suppressed, Some(false));
    assert_eq!(own.header_suppressed, Some(true));
    assert_eq!(own.row_fill_none, [true, false, true]);
}

#[test]
fn a_tables_own_flags_survive_both_encodings() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1032] {
        for (title, header) in [(true, false), (false, true), (true, true)] {
            let mut table = Table::new(Vector3::ZERO, 3, 1);
            let own = LegacyTableStyleOverride {
                flags: 0x0703,
                title_suppressed: Some(title),
                header_suppressed: Some(header),
                row_fill_none: vec![false, true, true],
                ..Default::default()
            };
            table.legacy_style_override = Some(own);
            for back in round_trips(table, version) {
                let own = back.legacy_style_override.expect("the table's own style");
                assert_eq!(own.title_suppressed, Some(title), "{version:?}");
                assert_eq!(own.header_suppressed, Some(header), "{version:?}");
                assert_eq!(own.row_fill_none, [false, true, true], "{version:?}");
            }
        }
    }
}

#[test]
fn a_hidden_border_of_the_table_content_stays_hidden() {
    let mut table = Table::new(Vector3::ZERO, 1, 1);
    let mut style = CellStyle::new();
    style.applied_border_edges = CellEdgeFlags::TOP | CellEdgeFlags::BOTTOM;
    style.top_border.invisible = true;
    table.rows[0].style = Some(style);
    for back in round_trips(table, DxfVersion::AC1032) {
        let style = back.rows[0].style.as_ref().expect("the row's style");
        assert!(style.top_border.invisible);
        assert!(!style.bottom_border.invisible);
    }
}
