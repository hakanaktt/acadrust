//! The DXF writer keeps the paper-space header variables ($PINSBASE,
//! $PEXTMIN, $PEXTMAX, $PLIMMIN, $PLIMMAX) and $MENU, which the DXF reader
//! already reads: a DXF round trip must not reset them.

use std::io::Cursor;

use acadrust::types::{Vector2, Vector3};
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter};

fn round_trip(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().expect("write DXF");
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF")
}

fn document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.version = version;
    let h = &mut doc.header;
    h.paper_space_insertion_base = Vector3::new(1.5, 2.5, 0.0);
    h.paper_space_extents_min = Vector3::new(1.25, 0.75, 0.0);
    h.paper_space_extents_max = Vector3::new(10.25, 7.25, 0.0);
    h.paper_space_limits_min = Vector2::new(-0.5, -0.25);
    h.paper_space_limits_max = Vector2::new(11.5, 8.5);
    h.menu_name = "acad".to_string();
    doc
}

#[test]
fn paper_space_extents_and_limits_survive_a_dxf_round_trip() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1032] {
        let back = round_trip(&document(version));
        let h = &back.header;
        assert_eq!(
            h.paper_space_extents_min,
            Vector3::new(1.25, 0.75, 0.0),
            "$PEXTMIN ({version:?})"
        );
        assert_eq!(
            h.paper_space_extents_max,
            Vector3::new(10.25, 7.25, 0.0),
            "$PEXTMAX ({version:?})"
        );
        assert_eq!(
            h.paper_space_limits_min,
            Vector2::new(-0.5, -0.25),
            "$PLIMMIN ({version:?})"
        );
        assert_eq!(
            h.paper_space_limits_max,
            Vector2::new(11.5, 8.5),
            "$PLIMMAX ({version:?})"
        );
    }
}

#[test]
fn paper_space_insertion_base_survives_a_dxf_round_trip() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1032] {
        let back = round_trip(&document(version));
        assert_eq!(
            back.header.paper_space_insertion_base,
            Vector3::new(1.5, 2.5, 0.0),
            "$PINSBASE ({version:?})"
        );
    }
}

#[test]
fn menu_name_survives_a_dxf_round_trip() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1032] {
        let back = round_trip(&document(version));
        assert_eq!(back.header.menu_name, "acad", "$MENU ({version:?})");
    }
}
