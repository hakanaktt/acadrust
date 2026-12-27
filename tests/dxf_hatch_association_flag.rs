//! HATCH group 71 can be set even when every path has zero source objects.
use acadrust::{CadDocument, DxfReader, DxfWriter, EntityType, Handle};
use std::io::Cursor;

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn source(flag: u8) -> CadDocument {
    let dxf = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n0\nENDSEC\n\
         0\nSECTION\n2\nENTITIES\n0\nHATCH\n5\nAB\n100\nAcDbEntity\n8\n0\n100\nAcDbHatch\n\
         10\n0\n20\n0\n30\n0\n210\n0\n220\n0\n230\n1\n2\nSOLID\n70\n1\n71\n{flag}\n91\n1\n\
         92\n3\n72\n0\n73\n1\n93\n3\n10\n0\n20\n0\n10\n4\n20\n0\n10\n0\n20\n4\n97\n0\n\
         75\n0\n76\n1\n98\n0\n0\nENDSEC\n0\nEOF\n"
    );
    read(dxf.into_bytes())
}

fn assert_empty_sources(doc: &CadDocument, flag: bool) {
    let Some(EntityType::Hatch(hatch)) = doc.get_entity(Handle::new(0xAB)) else {
        panic!("missing HATCH");
    };
    assert_eq!(hatch.paths.len(), 1);
    assert!(hatch.paths[0].boundary_handles.is_empty());
    assert_eq!(hatch.is_associative, flag);
}

#[test]
fn empty_source_list_preserves_the_loaded_associativity_flag() {
    for flag in [false, true] {
        let doc = source(u8::from(flag));
        assert_empty_sources(&doc, flag);
        for writer in [DxfWriter::new(&doc), DxfWriter::new_binary(&doc)] {
            assert_empty_sources(&read(writer.write_to_vec().unwrap()), flag);
        }
    }
}

#[test]
fn filtering_invalid_source_handles_still_clears_the_flag() {
    let mut doc = source(1);
    let Some(EntityType::Hatch(hatch)) = doc.get_entity_mut(Handle::new(0xAB)) else {
        panic!("missing HATCH");
    };
    hatch.paths[0].boundary_handles = vec![Handle::NULL, Handle::new(0xDEADBEEF)];
    for writer in [DxfWriter::new(&doc), DxfWriter::new_binary(&doc)] {
        assert_empty_sources(&read(writer.write_to_vec().unwrap()), false);
    }
}

#[test]
fn explicit_detachment_and_new_empty_associations_are_not_preserved() {
    for flag in [false, true] {
        let mut doc = source(u8::from(flag));
        let Some(EntityType::Hatch(hatch)) = doc.get_entity_mut(Handle::new(0xAB)) else {
            panic!("missing HATCH");
        };
        hatch.is_associative = !flag;
        assert_empty_sources(&read(DxfWriter::new(&doc).write_to_vec().unwrap()), false);
    }
}

#[test]
fn empty_source_exception_does_not_follow_a_version_conversion() {
    let doc = source(1);
    let bytes = DxfWriter::new(&doc)
        .with_version(acadrust::DxfVersion::AC1021)
        .write_to_vec()
        .unwrap();
    assert_empty_sources(&read(bytes), false);
}
