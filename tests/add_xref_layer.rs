//! `CadDocument::add_xref_layer`: the layer-table row of an attached xref's layer, under the xref's name in this drawing.

use acadrust::tables::{BlockRecord, Layer};
use acadrust::types::{Color, DxfVersion};
use acadrust::{CadDocument, DwgReader, DwgWriter};

fn doc_with_xref(block_name: &str, path: &str) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut record = BlockRecord::new(block_name);
    record.xref_path = path.to_string();
    record.flags.is_xref = true;
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    doc.block_records.add(record).unwrap();
    doc
}

#[test]
fn the_row_is_named_after_the_xref_in_this_drawing_not_its_file() {
    let mut doc = doc_with_xref("DESIGN-ALIAS", "./XR-00-DESIGN.dwg");
    let mut state = Layer::new("ignored");
    state.flags.frozen = true;
    state.color = Color::Index(30);
    let handle = doc.add_xref_layer("DESIGN-ALIAS", "ROAD_PR_KERB", &state).unwrap();

    let row = doc.layers.get("DESIGN-ALIAS|ROAD_PR_KERB").expect("row");
    assert_eq!(row.handle, handle);
    assert!(row.flags.xref_dependent);
    assert!(row.flags.frozen);
    assert_eq!(row.color, Color::Index(30));
    let record = doc.block_records.get("DESIGN-ALIAS").unwrap();
    assert_eq!(row.xref_block_record_handle, record.handle);
}

#[test]
fn unknown_blocks_non_xrefs_and_repeats_are_refused() {
    let mut doc = doc_with_xref("X", "./x.dwg");
    let template = Layer::new("t");
    doc.add_xref_layer("NOPE", "A", &template).unwrap_err();
    doc.add_xref_layer("*Model_Space", "A", &template).unwrap_err();
    doc.add_xref_layer("X", "A", &template).unwrap();
    doc.add_xref_layer("X", "A", &template).unwrap_err();
}

#[test]
fn the_rows_survive_a_dwg_round_trip() {
    let mut doc = doc_with_xref("X", "./x.dwg");
    let mut template = Layer::new("t");
    template.flags.off = true;
    doc.add_xref_layer("X", "A", &template).unwrap();
    doc.add_xref_layer("X", "B", &Layer::new("t")).unwrap();
    doc.header.retain_xref_visibility = true;

    let bytes = DwgWriter::write_to_vec(&doc).expect("write");
    let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().expect("read");
    let a = back.layers.get("X|A").expect("X|A");
    assert!(a.flags.xref_dependent && a.flags.off);
    assert!(!back.layers.get("X|B").expect("X|B").flags.off);
    assert_eq!(a.xref_block_record_handle, back.block_records.get("X").unwrap().handle);
    assert!(back.header.retain_xref_visibility);
}

/// #1183: a layer on a linetype of the xref's own file ends up on that
/// linetype's xref-dependent row, `<xref>|<linetype>`, which survives a DWG
/// round-trip instead of falling back to Continuous.
#[test]
fn a_layer_on_the_xrefs_own_linetype_keeps_it() {
    use acadrust::tables::LineType;
    let mut doc = doc_with_xref("ALIAS", "./xref.dwg");
    let mut hidden = LineType::new("HIDDEN2");
    hidden.add_element(acadrust::tables::LineTypeElement::dash(0.25));
    hidden.add_element(acadrust::tables::LineTypeElement::space(-0.125));
    let lt = doc.add_xref_linetype("ALIAS", &hidden).unwrap();
    assert_eq!(doc.add_xref_linetype("ALIAS", &hidden).unwrap(), lt, "added once");
    let mut template = Layer::new("ROAD");
    template.line_type = "HIDDEN2".into();
    doc.add_xref_layer("ALIAS", "ROAD", &template).unwrap();
    let mut plain = Layer::new("KERB");
    plain.line_type = "Continuous".into();
    doc.add_xref_layer("ALIAS", "KERB", &plain).unwrap();

    let bytes = DwgWriter::write_to_vec(&doc).expect("write");
    let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().expect("read");
    assert_eq!(back.layers.get("ALIAS|ROAD").unwrap().line_type, "ALIAS|HIDDEN2");
    assert_eq!(back.layers.get("ALIAS|KERB").unwrap().line_type, "Continuous");
    let row = back.line_types.get("ALIAS|HIDDEN2").expect("xref linetype row");
    assert!(row.xref_dependent);
    assert_eq!(row.xref_block_record_handle, back.block_records.get("ALIAS").unwrap().handle);
    assert_eq!(row.elements.len(), 2);
}
