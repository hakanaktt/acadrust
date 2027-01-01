//! A block that still names an xref file but holds its own entities is
//! ordinary content: a bound or detached reference keeps its path, and its
//! geometry lives in the drawing. Only an xref whose block is empty (the
//! content is in the external file) is reported as unresolved.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Insert, Line};
use acadrust::render::{compile, CompileOptions};
use acadrust::types::Vector3;
use acadrust::{BlockRecord, CadDocument};

fn doc_with_block(xref_path: &str, flagged: bool, with_content: bool) -> (CadDocument, acadrust::types::Handle) {
    let mut doc = CadDocument::new();
    let mut record = BlockRecord::new("REF");
    record.xref_path = xref_path.to_string();
    record.flags.is_xref = flagged;
    doc.block_records.add(record).unwrap();
    if with_content {
        let line = doc.add_entity(EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0))).unwrap();
        doc.block_records.get_mut("*Model_Space").unwrap().entity_handles.retain(|&h| h != line);
        doc.block_records.get_mut("REF").unwrap().entity_handles.push(line);
    }
    let insert = doc.add_entity(EntityType::Insert(Box::new(Insert::new("REF".to_string(), Vector3::ZERO)))).unwrap();
    (doc, insert)
}

#[test]
fn a_block_with_an_xref_path_and_entities_is_drawn() {
    let (doc, insert) = doc_with_block(r"..\plans\ground floor.dwg", false, true);
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.strokes.len(), 1, "{:?}", scene.skipped);
    assert_eq!(scene.strokes[0].source.selection_handle(), insert);
    assert!(scene.skipped.is_empty());
}

#[test]
fn an_empty_xref_block_is_unresolved() {
    let (doc, insert) = doc_with_block(r"..\plans\ground floor.dwg", true, false);
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.is_empty());
    assert!(scene.skipped.iter().any(|s| s.source.handle == insert && s.reason == "unresolved xref"));
}
