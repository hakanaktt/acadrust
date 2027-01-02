//! A DWG keeps no viewport IDs: a reader takes the first viewport of the
//! layout's list for the overall one. The viewport that carries ID 1 must
//! therefore head that list when a DWG is written, whatever the order of the
//! entities and even when the source gave the layout no list (a DXF without
//! an OBJECTS section). Otherwise the sheet itself reads back as one more
//! authored viewport, or an authored one takes its place and loses its view.

use acadrust::entities::{EntityType, Viewport};
use acadrust::objects::{Layout, ObjectType};
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::fmt::Write;
use std::io::Cursor;

const SHEET: (i16, f64, f64) = (1, 420.0, 297.0);
const AUTHORED: (i16, f64, f64) = (2, 380.0, 200.0);

fn viewport((id, width, height): (i16, f64, f64)) -> EntityType {
    let mut viewport = Viewport::new();
    viewport.id = id;
    viewport.center = Vector3::new(210.0, 148.5, 0.0);
    viewport.width = width;
    viewport.height = height;
    EntityType::Viewport(Box::new(viewport))
}

fn layout_mut<'a>(doc: &'a mut CadDocument, name: &str) -> &'a mut Layout {
    doc.objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::Layout(layout) if layout.name == name => Some(layout),
            _ => None,
        })
        .expect("layout")
}

/// The ID and size of every paper-space viewport, by ID.
fn viewports(doc: &CadDocument) -> Vec<(i16, f64, f64)> {
    let mut found: Vec<_> = doc
        .block_records
        .iter()
        .filter(|block| block.is_paper_space())
        .flat_map(|block| &block.entity_handles)
        .filter_map(|handle| match doc.get_entity(*handle) {
            Some(EntityType::Viewport(viewport)) => {
                Some((viewport.id, viewport.width, viewport.height))
            }
            _ => None,
        })
        .collect();
    found.sort_by_key(|(id, ..)| *id);
    found
}

/// A document whose "Sheet" layout holds `entities` in that order and lists
/// no viewport.
fn sheet_with(entities: [(i16, f64, f64); 2]) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.add_layout("Sheet").unwrap();
    let block = layout_mut(&mut doc, "Sheet").block_record;
    let created: Vec<Handle> = doc
        .block_records
        .iter()
        .find(|record| record.handle == block)
        .expect("block")
        .entity_handles
        .clone();
    for handle in created {
        doc.remove_entity(handle);
    }
    for entity in entities {
        doc.add_entity_to_layout(viewport(entity), "Sheet").unwrap();
    }
    let layout = layout_mut(&mut doc, "Sheet");
    layout.viewports.clear();
    layout.viewport = Handle::NULL;
    doc
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// A DXF with a sheet and one authored viewport, and no OBJECTS section.
fn dxf_without_objects(entities: [(i16, f64, f64); 2]) -> String {
    let mut text = "0\nSECTION\n2\nENTITIES\n".to_string();
    for (id, width, height) in entities {
        write!(
            text,
            "0\nVIEWPORT\n8\n0\n67\n1\n10\n210.0\n20\n148.5\n30\n0.0\n40\n{width}\n41\n{height}\n68\n{id}\n69\n{id}\n"
        )
        .unwrap();
    }
    text.push_str("0\nENDSEC\n0\nEOF\n");
    text
}

#[test]
fn a_dxf_without_an_objects_section_keeps_its_sheet_and_its_viewport() {
    for entities in [[SHEET, AUTHORED], [AUTHORED, SHEET]] {
        let text = dxf_without_objects(entities);
        let mut doc = DxfReader::from_reader(Cursor::new(text.into_bytes()))
            .unwrap()
            .read()
            .unwrap();
        assert_eq!(viewports(&doc), [SHEET, AUTHORED], "as read from the DXF");
        doc.version = DxfVersion::AC1032;

        assert_eq!(
            viewports(&through_dwg(&doc)),
            [SHEET, AUTHORED],
            "{entities:?}"
        );
    }
}

#[test]
fn a_dxf_whose_sheet_comes_after_its_viewport_keeps_both() {
    let text = DxfWriter::new(&sheet_with([AUTHORED, SHEET]))
        .write_to_vec()
        .unwrap();
    let doc = DxfReader::from_reader(Cursor::new(text))
        .unwrap()
        .read()
        .unwrap();
    assert_eq!(viewports(&doc), [SHEET, AUTHORED], "as read from the DXF");

    assert_eq!(viewports(&through_dwg(&doc)), [SHEET, AUTHORED]);
}

#[test]
fn a_layout_that_lists_no_viewport_is_written_with_its_sheet_first() {
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1024,
        DxfVersion::AC1032,
    ] {
        for entities in [[SHEET, AUTHORED], [AUTHORED, SHEET]] {
            let mut doc = sheet_with(entities);
            doc.version = version;

            let read = through_dwg(&doc);

            assert_eq!(
                viewports(&read),
                [SHEET, AUTHORED],
                "{version:?} {entities:?}"
            );
        }
    }
}

/// The list and the active viewport of a layout that already names its sheet
/// first are written as they are.
#[test]
fn a_layout_that_lists_its_sheet_first_is_left_alone() {
    let mut doc = sheet_with([AUTHORED, SHEET]);
    let block = layout_mut(&mut doc, "Sheet").block_record;
    let handles = doc
        .block_records
        .iter()
        .find(|record| record.handle == block)
        .expect("block")
        .entity_handles
        .clone();
    let [authored, sheet] = handles[..] else {
        panic!("{handles:?}")
    };
    let layout = layout_mut(&mut doc, "Sheet");
    layout.viewports = vec![sheet, authored];
    layout.viewport = authored;

    let mut read = through_dwg(&doc);

    assert_eq!(viewports(&read), [SHEET, AUTHORED]);
    let layout = layout_mut(&mut read, "Sheet");
    assert_eq!(layout.viewports, [sheet, authored]);
    assert_eq!(layout.viewport, authored);
}
