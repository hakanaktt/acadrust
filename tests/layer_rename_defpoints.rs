use acadrust::entities::Line;
use acadrust::tables::Layer;
use acadrust::{CadDocument, EntityType};

#[test]
fn defpoints_can_be_renamed() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("Defpoints")).unwrap();

    document.rename_layer("Defpoints", "Defs").unwrap();

    assert!(document.layers.contains("Defs"));
    assert!(!document.layers.contains("Defpoints"));
}

#[test]
fn renaming_defpoints_moves_what_is_on_it() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("Defpoints")).unwrap();
    let mut line = Line::new();
    line.common.layer = "defpoints".to_string();
    let handle = document.add_entity(EntityType::Line(line)).unwrap();

    document.rename_layer("Defpoints", "Defs").unwrap();

    assert_eq!(document.get_entity(handle).unwrap().common().layer, "Defs");
}

#[test]
fn layer_zero_is_still_refused() {
    let mut document = CadDocument::new();
    document.layers.add(Layer::new("Defpoints")).unwrap();

    document.rename_layer("0", "Zero").unwrap_err();
    document.rename_layer("Defpoints", "0").unwrap_err();

    assert!(document.layers.contains("0"));
    assert!(document.layers.contains("Defpoints"));
}
