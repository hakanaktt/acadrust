use acadrust::entities::Line;
use acadrust::tables::Layer;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, EntityType, Handle};

#[test]
fn rename_layer_updates_references_and_current_handle() {
    let mut document = CadDocument::new();
    let layer = Layer::new("TEST");
    document.layers.add(layer).unwrap();
    let mut line = Line::new();
    line.common.layer = "test".to_string();
    let entity_handle = document.add_entity(EntityType::Line(line)).unwrap();
    document.header.current_layer_name = "Test".to_string();
    document.header.current_layer_handle = Handle::NULL;

    let layer_handle = document.rename_layer("test", "Renamed").unwrap();

    assert!(layer_handle.is_valid());
    assert_eq!(document.layers.get("Renamed").unwrap().name, "Renamed");
    assert_eq!(
        document.get_entity(entity_handle).unwrap().common().layer,
        "Renamed"
    );
    assert_eq!(document.header.current_layer_name, "Renamed");
    assert_eq!(document.header.current_layer_handle, layer_handle);
}

#[test]
fn rename_layer_allows_unicode_case_change() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("é")).unwrap();

    document.rename_layer("é", "É").unwrap();

    assert_eq!(document.layers.get("é").unwrap().name, "É");
}

#[test]
fn rename_layer_rejections_leave_document_unchanged() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("First")).unwrap();
    document.layers.add(Layer::new("Second")).unwrap();
    let mut line = Line::new();
    line.common.layer = "First".to_string();
    let entity_handle = document.add_entity(EntityType::Line(line)).unwrap();

    document.rename_layer("First", "Second").unwrap_err();
    document.rename_layer("0", "Zero").unwrap_err();

    assert!(document.layers.contains("First"));
    assert!(document.layers.contains("Second"));
    assert_eq!(
        document.get_entity(entity_handle).unwrap().common().layer,
        "First"
    );
}

#[test]
fn rename_layer_updates_saved_state_and_xdata_references() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("First")).unwrap();
    document.header.current_layer_name = "First".to_string();
    document.capture_layer_state("Saved", "");
    let mut line = Line::new();
    let mut record = ExtendedDataRecord::new("APP");
    record.add_value(XDataValue::LayerName("fIrSt".to_string()));
    line.common.extras_mut().extended_data.add_record(record);
    let entity_handle = document.add_entity(EntityType::Line(line)).unwrap();

    document.rename_layer("First", "Renamed").unwrap();

    assert_eq!(
        document.layer_state("Saved").unwrap().current_layer,
        "Renamed"
    );
    let values = &document
        .get_entity(entity_handle)
        .unwrap()
        .common()
        .extended_data()
        .records()[0]
        .values;
    assert!(matches!(&values[0], XDataValue::LayerName(name) if name == "Renamed"));
}

#[test]
fn rename_layer_keeps_raw_xdata_when_handle_is_preserved() {
    let mut document = CadDocument::new();
    let mut layer = Layer::new("First");
    layer.handle = Handle::new(0x100);
    document.layers.add(layer).unwrap();
    let app_handle = document.app_ids.get("ACAD").unwrap().handle.value();
    let mut line = Line::new();
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::LayerName("First".to_string()));
    line.common.extras_mut().extended_data.add_record(record);
    line.common
        .extras_mut()
        .extended_data
        .raw_dwg_eed
        .push((app_handle, vec![3, 0]));
    let entity_handle = document.add_entity(EntityType::Line(line)).unwrap();

    document.rename_layer("First", "Renamed").unwrap();

    assert_eq!(
        document
            .get_entity(entity_handle)
            .unwrap()
            .common()
            .extended_data()
            .raw_dwg_eed
            .len(),
        1
    );
}

#[test]
fn rename_layer_drops_raw_xdata_when_handle_is_repaired() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("First")).unwrap();
    let app_handle = document.app_ids.get("ACAD").unwrap().handle.value();
    let mut line = Line::new();
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::LayerName("First".to_string()));
    line.common.extras_mut().extended_data.add_record(record);
    line.common
        .extras_mut()
        .extended_data
        .raw_dwg_eed
        .push((app_handle, vec![3, 0]));
    let entity_handle = document.add_entity(EntityType::Line(line)).unwrap();

    document.rename_layer("First", "Renamed").unwrap();

    assert!(document
        .get_entity(entity_handle)
        .unwrap()
        .common()
        .extended_data()
        .raw_dwg_eed
        .is_empty());
}

#[test]
fn rename_layer_reaches_the_attributes_of_a_block_reference() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("A")).unwrap();
    let mut insert =
        acadrust::entities::Insert::new("*Model_Space", acadrust::Vector3::new(0.0, 0.0, 0.0));
    let mut attribute = acadrust::entities::AttributeEntity::default();
    attribute.common.layer = "A".into();
    insert.attributes.push(attribute);
    let handle = document.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    document.rename_layer("A", "B").unwrap();
    let Some(EntityType::Insert(insert)) = document.get_entity(handle) else {
        panic!("insert")
    };
    assert_eq!(insert.attributes[0].common.layer, "B");
}

#[test]
fn rename_layer_reaches_the_extended_data_of_an_attribute() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("A")).unwrap();
    let mut insert = acadrust::entities::Insert::new("*Model_Space", acadrust::Vector3::ZERO);
    let mut attribute = acadrust::entities::AttributeEntity::default();
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::LayerName("A".into()));
    attribute.common.extras_mut().extended_data.add_record(record);
    insert.attributes.push(attribute);
    let handle = document.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    document.rename_layer("A", "B").unwrap();
    let Some(EntityType::Insert(insert)) = document.get_entity(handle) else {
        panic!("insert")
    };
    let record = &insert.attributes[0].common.extended_data().records()[0];
    assert!(matches!(&record.values[0], XDataValue::LayerName(name) if name == "B"));
}

#[test]
fn renaming_many_at_once_matches_renaming_one_at_a_time() {
    let build = || {
        let mut document = CadDocument::new();
        for name in ["A", "B", "C"] {
            document.layers.add(Layer::new(name)).unwrap();
            let mut line = Line::new();
            line.common.layer = name.to_string();
            document.add_entity(EntityType::Line(line)).unwrap();
        }
        document.header.current_layer_name = "B".into();
        document
    };
    // a chain: A leaves its name free for B
    let renames = [("A", "X"), ("B", "A"), ("C", "c")];
    let mut one = build();
    let singly: Vec<_> = renames
        .iter()
        .map(|(old, new)| one.rename_layer(old, new).unwrap())
        .collect();
    let mut all = build();
    assert_eq!(all.rename_layers(&renames).unwrap(), singly);
    let layers = |d: &CadDocument| d.entities().map(|e| e.common().layer.clone()).collect::<Vec<_>>();
    assert_eq!(layers(&all), ["X", "A", "c"]);
    assert_eq!(layers(&all), layers(&one));
    assert_eq!(all.header.current_layer_name, "A");
}

#[test]
fn a_refused_rename_in_a_batch_changes_nothing() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("A")).unwrap();
    document.layers.add(Layer::new("B")).unwrap();
    let before = document.clone();
    document.rename_layers(&[("A", "X"), ("B", "x")]).unwrap_err();
    assert_eq!(document, before);
}
