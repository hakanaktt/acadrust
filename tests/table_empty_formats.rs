//! Imported empty format headers must stay separate from actual overrides.
use acadrust::entities::table::{CellStyle, CellStyleType};
use acadrust::entities::{EntityType, Table};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

#[test]
fn empty_formats_follow_their_owners_and_yield_to_an_explicit_override() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(version);
        let mut t = Table::new(Vector3::ZERO, 2, 2);
        t.empty_base_style_type = Some(4);
        t.columns[0].empty_style_type = Some(3);
        t.columns[1].empty_style_type = Some(0);
        t.rows[0].empty_style_type = Some(2);
        t.rows[1].empty_style_type = Some(0);
        t.rows[0].cells[0].empty_style_type = Some(257);
        t.rows[0].cells[1].empty_style_type = Some(0);
        t.rows[1].style = Some(CellStyle {
            style_type: CellStyleType::Row,
            text_height: 7.5,
            ..CellStyle::new()
        });
        t.rows.swap(0, 1);
        let id = doc.add_entity(EntityType::Table(Box::new(t))).unwrap();
        for binary in [false, true] {
            let mut writer = DxfWriter::new(&doc);
            writer.set_binary(binary);
            let dxf = DxfReader::from_reader(Cursor::new(writer.write_to_vec().unwrap()))
                .unwrap()
                .read()
                .unwrap();
            let dwg = DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&dxf).unwrap()))
                .read()
                .unwrap();
            for loaded in [&dxf, &dwg] {
                let Some(EntityType::Table(table)) = loaded.get_entity(id) else {
                    panic!("missing table");
                };
                assert_eq!(table.empty_base_style_type, Some(4));
                assert_eq!(table.columns[0].empty_style_type, Some(3));
                assert_eq!(table.columns[1].empty_style_type, Some(0));
                let style = table.rows[0].style.as_ref().unwrap();
                assert_eq!(style.style_type, CellStyleType::Row);
                assert_eq!(style.text_height, 7.5);
                assert_eq!(table.rows[0].empty_style_type, None);
                assert!(table.rows[1].style.is_none());
                assert_eq!(table.rows[1].empty_style_type, Some(2));
                assert_eq!(table.rows[1].cells[0].empty_style_type, Some(257));
                assert_eq!(table.rows[1].cells[1].empty_style_type, Some(0));
            }
        }
    }
}
