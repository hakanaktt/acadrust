//! A MULTILEADER with text takes a field like an MTEXT: `set_text_field` puts
//! it on the leader, its text shows the value, and it goes through a DWG and a
//! DXF.

use std::io::Cursor;

use acadrust::entities::{EntityType, MultiLeader};
use acadrust::fields::{FieldContext, NewField};
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

struct Context;

impl FieldContext for Context {
    fn now_julian(&self) -> f64 {
        2460000.0
    }
}

fn leader(doc: &mut CadDocument) -> Handle {
    let leader = MultiLeader::with_text(
        "before",
        Vector3::new(3.0, 3.0, 0.0),
        vec![Vector3::ZERO, Vector3::new(2.0, 2.0, 0.0)],
    );
    doc.add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap()
}

/// A field of the formula 2+3 whose cached value is `cached`.
fn put_field(doc: &mut CadDocument, host: Handle, cached: &str) -> Option<Handle> {
    doc.set_text_field(
        host,
        "%<\\_FldIdx 0>% m",
        vec![NewField::new("\\AcExpr (2+3)", cached)],
    )
}

fn text(doc: &CadDocument, host: Handle) -> &str {
    match doc.get_entity(host) {
        Some(EntityType::MultiLeader(leader)) => &leader.context.text_string,
        other => panic!("a MULTILEADER, not {other:?}"),
    }
}

#[test]
fn a_field_is_put_on_a_multileader() {
    let mut doc = CadDocument::new();
    let host = leader(&mut doc);
    assert!(put_field(&mut doc, host, "5").is_some());
    assert_eq!(text(&doc, host), "5 m");
    assert!(doc.remove_text_field(host));
    assert_eq!(text(&doc, host), "5 m");
    assert!(!doc.remove_text_field(host));
}

#[test]
fn the_field_of_a_multileader_is_evaluated() {
    let mut doc = CadDocument::new();
    let host = leader(&mut doc);
    put_field(&mut doc, host, "0").expect("the field is put on");
    assert_eq!(text(&doc, host), "0 m");
    let (changed, _) = doc.update_fields(&Context, 63, Some(&[host]));
    assert_eq!(changed, [host]);
    assert_eq!(text(&doc, host), "5 m");
}

#[test]
fn the_field_of_a_multileader_goes_through_a_dwg_and_a_dxf() {
    for version in [DxfVersion::AC1021, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(version);
        let host = leader(&mut doc);
        put_field(&mut doc, host, "5").expect("the field is put on");
        let dwg = DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&doc).unwrap()))
            .read()
            .unwrap();
        let dxf = DxfReader::from_reader(Cursor::new(
            DxfWriter::new(&doc).write_to_vec().unwrap(),
        ))
        .unwrap()
        .read()
        .unwrap();
        for mut back in [dwg, dxf] {
            assert_eq!(text(&back, host), "5 m", "{version:?}");
            assert!(back.remove_text_field(host), "{version:?}");
        }
    }
}

/// A leader without text takes none.
#[test]
fn a_multileader_without_text_takes_no_field() {
    let mut doc = CadDocument::new();
    let host = leader(&mut doc);
    let Some(EntityType::MultiLeader(entity)) = doc.get_entity_mut(host) else {
        panic!("the leader");
    };
    entity.context.has_text_contents = false;
    assert!(put_field(&mut doc, host, "5").is_none());
}
