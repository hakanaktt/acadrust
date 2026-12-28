//! The pair that marks an object of an older version (`AcDbSavedByObjectVersion`, 0) goes into its ACAD data and takes
//! 31 bytes there before R2007. One application's XDATA block holds at most 32,767 bytes in a DWG: ACAD data that is
//! over the limit with the pair must be reported by the write, as any larger record is (#842), not left out.

use acadrust::entities::{EntityType, Light, Surface, SurfaceKind};
use acadrust::objects::{
    DynamicBlockData, DynamicBlockObject, ObjectType, SolidHistoryOperation, SolidHistorySweep,
    VisualStyle,
};
use acadrust::types::{DxfVersion, Handle};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

/// 32,760 bytes: under the limit alone, over it with the pair.
const OVER_WITH_THE_PAIR: usize = 10_920;
/// 32,700 bytes: under the limit with the pair too.
const UNDER_WITH_THE_PAIR: usize = 10_900;

/// ACAD data of `count` integers of three bytes each.
fn acad(count: usize) -> ExtendedDataRecord {
    let mut record = ExtendedDataRecord::new("ACAD");
    record.values = vec![XDataValue::Integer16(7); count];
    record
}

fn with_entity(mut entity: EntityType, version: DxfVersion, count: usize) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    entity.common_mut().extras_mut().extended_data.add_record(acad(count));
    let handle = doc.add_entity(entity).unwrap();
    (doc, handle)
}

fn light() -> EntityType {
    EntityType::Light(Box::new(Light::new()))
}

fn with_history(version: DxfVersion, count: usize) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let mut object = DynamicBlockObject::new("ACSH_EXTRUSION_CLASS", "AcDbShExtrusion");
    let handle = doc.allocate_handle();
    object.handle = handle;
    object.owner = doc.header.named_objects_dict_handle;
    object.data = DynamicBlockData::SolidHistoryNode(SolidHistoryOperation::Extrusion(Box::<
        SolidHistorySweep,
    >::default(
    )));
    doc.objects.insert(handle, ObjectType::DynamicBlock(object));
    doc.set_object_xdata_record(handle, acad(count));
    (doc, handle)
}

fn with_visual_style(version: DxfVersion, count: usize) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let dictionary = doc.header.acad_visualstyle_dict_handle;
    let mut style = VisualStyle::new();
    let handle = doc.allocate_handle();
    style.handle = handle;
    style.owner = dictionary;
    doc.objects.insert(handle, ObjectType::VisualStyle(style));
    if let Some(ObjectType::Dictionary(entries)) = doc.objects.get_mut(&dictionary) {
        entries.add_entry("Probe", handle);
    }
    doc.set_object_xdata_record(handle, acad(count));
    (doc, handle)
}

fn assert_reported((doc, handle): (CadDocument, Handle), what: &str) {
    match DwgWriter::write_to_vec(&doc) {
        Ok(_) => panic!("{what}: the write succeeded without the ACAD data"),
        Err(error) => {
            let message = error.to_string();
            assert!(message.contains("ACAD"), "{what}: {message}");
            assert!(message.contains(&handle.to_string()), "{what}: {message}");
        }
    }
}

/// How many of the integers a light has after a save.
fn integers_kept(version: DxfVersion, count: usize) -> usize {
    let (doc, handle) = with_entity(light(), version, count);
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let data = &back
        .get_entity(handle)
        .expect("the light")
        .common()
        .extended_data();
    data.get_record("ACAD").map_or(0, |record| {
        let own = |value: &&XDataValue| **value == XDataValue::Integer16(7);
        record.values.iter().filter(own).count()
    })
}

#[test]
fn an_entity_over_the_limit_with_the_pair_is_reported() {
    let extruded = EntityType::Surface(Box::new(Surface::new(SurfaceKind::Extruded)));
    for (entity, what) in [(light(), "light"), (extruded, "extruded surface")] {
        assert_reported(
            with_entity(entity, DxfVersion::AC1018, OVER_WITH_THE_PAIR),
            what,
        );
    }
}

#[test]
fn an_object_over_the_limit_with_the_pair_is_reported() {
    assert_reported(
        with_history(DxfVersion::AC1018, OVER_WITH_THE_PAIR),
        "history",
    );
    assert_reported(
        with_visual_style(DxfVersion::AC1018, OVER_WITH_THE_PAIR),
        "visual style",
    );
}

#[test]
fn data_that_fits_is_kept_whole() {
    assert_eq!(
        integers_kept(DxfVersion::AC1018, UNDER_WITH_THE_PAIR),
        UNDER_WITH_THE_PAIR
    );
    // No pair in the newer form.
    assert_eq!(
        integers_kept(DxfVersion::AC1032, OVER_WITH_THE_PAIR),
        OVER_WITH_THE_PAIR
    );
}
