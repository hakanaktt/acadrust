use acadrust::entities::Line;
use acadrust::types::Transparency;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType};
use std::io::Cursor;

const OPTIONAL: [&str; 3] = ["AcadAnnotative", "AcCmTransparency", "AcAecLayerStandard"];

fn sparse() -> CadDocument {
    let mut d = CadDocument::with_version(DxfVersion::AC1032);
    for app in OPTIONAL {
        d.app_ids.remove(app).unwrap();
    }
    d
}
fn cycle(d: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(d).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

#[test]
fn unrelated_line_keeps_only_source_registrations() {
    let mut d = CadDocument::with_version(DxfVersion::AC1015);
    for name in &OPTIONAL[1..] {
        d.app_ids.remove(name).unwrap();
    }
    let names = |doc: &CadDocument| {
        doc.app_ids
            .iter()
            .map(|a| (a.name.clone(), a.handle))
            .collect::<Vec<_>>()
    };
    let mut read = cycle(&d);
    read.add_entity(EntityType::Line(Line::from_coords(
        0., 0., 0., 100., 0., 0.,
    )))
    .unwrap();
    assert_eq!(names(&cycle(&read)), names(&d));
}

#[test]
fn derived_layer_and_style_data_survive_without_preseeded_apps() {
    let mut d = sparse();
    let layer = d.layers.get_mut("0").unwrap();
    layer.description = "section".into();
    layer.transparency = Transparency::T_50;
    d.text_styles.get_mut("Standard").unwrap().annotative = true;
    let read = cycle(&d);
    let result = read.layers.get("0").unwrap();
    assert_eq!(result.description, "section");
    assert_eq!(result.transparency, Transparency::T_50);
    assert!(read.text_styles.get("Standard").unwrap().annotative);
    assert!(OPTIONAL
        .iter()
        .all(|name| read.app_ids.contains(name) && !d.app_ids.contains(name)));
}
