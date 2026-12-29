//! Property tags written into a drawing without any, saved and read again.
#![cfg(feature = "aec")]

use std::io::Cursor;

use acadrust::classes::aec::property_tag::{
    add_property_tags, property_tags, set_property_tag_texts, NewPropertyTag, TagAttribute,
};
use acadrust::entities::{AttributeDefinition, EntityCommon, Line};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, EntityType};

fn text(tag: &str, text: &str) -> TagAttribute {
    TagAttribute { tag: tag.into(), text: text.into() }
}

fn saved(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// A block with one attribute that shows `PARTS:MATERIAL`.
fn tag_block(doc: &mut CadDocument) -> Handle {
    let mut record = BlockRecord::new("Parts Material");
    record.handle = doc.allocate_handle();
    let block = record.handle;
    doc.block_records.add(record).unwrap();
    let mut shown = AttributeDefinition::new("PARTS:MATERIAL".into(), "Material".into(), "--".into());
    shown.common.owner_handle = block;
    doc.add_entity(EntityType::AttributeDefinition(Box::new(shown))).unwrap();
    block
}

#[test]
fn a_tag_comes_back_with_its_object_and_texts() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(version);
        let line = Line::from_points(Vector3::ZERO, Vector3::new(5.0, 0.0, 0.0));
        let object = doc.add_entity(EntityType::Line(line)).unwrap();
        let block = tag_block(&mut doc);
        let new = |number: u32, texts| NewPropertyTag {
            object,
            common: EntityCommon::default(),
            origin: Vector3::new(2.0, 1.0, 0.0),
            scale: 2.5,
            identifier: format!("{{00000000-0000-4000-8000-{number:012}}}"),
            texts,
        };
        let tags = vec![new(1, vec![text("parts:material", "Steel")]), new(2, vec![])];
        let added = add_property_tags(&mut doc, "Parts Material", block, tags).unwrap();
        // The second time the multi-view block is there.
        add_property_tags(&mut doc, "Parts Material", block, vec![new(3, vec![])]).unwrap();
        add_property_tags(&mut doc, "Parts Material", Handle::new(1), vec![new(4, vec![])]).unwrap_err();
        set_property_tag_texts(&mut doc, &[(added[1], vec![text("PARTS:MATERIAL", "Çelik")])]).unwrap();

        let back = property_tags(&saved(&doc));
        assert_eq!(back, property_tags(&doc), "{version:?}");
        assert!(back.iter().all(|tag| tag.object == object));
        let shown: Vec<_> = back.iter().map(|tag| tag.attributes.clone()).collect();
        assert_eq!(shown, ["Steel", "Çelik", "--"].map(|shown| vec![text("PARTS:MATERIAL", shown)]), "{version:?}");
    }
}
