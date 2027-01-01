//! Single records are the ones a DWG file of the drawing holds.
#![cfg(feature = "civil")]

use std::io::Cursor;

use acadrust::classes::aec::civil::add_cogo_point;
use acadrust::entities::{EntityType, ExtendedEntityData, Line};
use acadrust::objects::ObjectType;
use acadrust::tables::Layer;
use acadrust::types::Vector3;
use acadrust::{CadDocument, DwgReader, DwgWriter};

fn saved(document: &CadDocument) -> CadDocument {
    let file = DwgWriter::write_to_vec(document).unwrap();
    DwgReader::from_stream(Cursor::new(file)).read().unwrap()
}

#[test]
fn an_encoded_record_is_the_one_in_the_file() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("Survey")).unwrap();
    let at = Vector3::new(155_000.0, 463_000.5, 1.25);
    let point = add_cogo_point(&mut document, Some(1), at, Some("POST"), None, None).unwrap();
    let line = document.add_entity(EntityType::Line(Line::new())).unwrap();
    let mut document = saved(&document);
    document.get_entity_mut(point).unwrap().common_mut().layer = "Survey".into();

    let handles: Vec<_> = document.objects.keys().copied().chain([point, line]).collect();
    let encoded = DwgWriter::encode_records(&document, handles).unwrap();
    let file = saved(&document);

    let Some(EntityType::Extended(entity)) = file.get_entity(point) else {
        panic!("the point is a civil entity");
    };
    let ExtendedEntityData::Civil(data) = &entity.data else {
        panic!("the point is a civil entity");
    };
    assert_eq!(entity.common.layer, "Survey");
    assert_eq!(Some(&encoded[&point].data), data.raw_dwg_data.as_ref());
    assert_eq!(encoded[&point].handle_bits, data.dwg_handle_bits);
    assert!(encoded.contains_key(&line));

    let objects: Vec<_> = (file.objects.iter())
        .filter_map(|(handle, object)| match object {
            ObjectType::Civil(object) => Some((handle, object)),
            _ => None,
        })
        .collect();
    assert!(!objects.is_empty());
    for (handle, object) in objects {
        assert_eq!(Some(&encoded[handle].data), object.raw_dwg_data.as_ref());
    }
}
