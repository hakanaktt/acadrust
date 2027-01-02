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
    // the multileader style of an older version registers its own application
    let mut read = cycle(&d);
    let source = names(&read);
    assert!(!source.iter().any(|(name, _)| OPTIONAL[1..].contains(&name.as_str())));
    read.add_entity(EntityType::Line(Line::from_coords(
        0., 0., 0., 100., 0., 0.,
    )))
    .unwrap();
    assert_eq!(names(&cycle(&read)), source);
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

#[test]
fn explicit_xdata_and_generated_data_share_a_registration() {
    use acadrust::xdata::{ExtendedDataRecord, XDataValue};
    let mut d = sparse();
    let mut line = Line::new();
    let mut record = ExtendedDataRecord::new("accmtransparency");
    record.add_value(XDataValue::Integer32(42));
    line.common.extended_data.upsert_record(record);
    let h = d.add_entity(EntityType::Line(line)).unwrap();
    d.layers.get_mut("0").unwrap().transparency = Transparency::T_50;
    let read = cycle(&d);
    assert_eq!(read.app_ids.len(), d.app_ids.len() + 1);
    assert_eq!(
        read.layers.get("0").unwrap().transparency,
        Transparency::T_50
    );
    assert_eq!(
        read.get_entity(h)
            .unwrap()
            .common()
            .extended_data
            .get_record("AcCmTransparency")
            .unwrap()
            .values,
        vec![XDataValue::Integer32(42)]
    );
}

#[test]
fn unused_source_app_keeps_its_extension_dictionary() {
    let mut d = sparse();
    let mut app = acadrust::tables::AppId::new("AcadAnnotative");
    let h = d.allocate_handle();
    app.handle = h;
    d.app_ids.add(app).unwrap();
    let dictionary = d.ensure_extension_dictionary(h);
    let read = cycle(&d);
    assert_eq!(read.app_ids.get("AcadAnnotative").unwrap().handle, h);
    assert_eq!(read.extension_dictionary_handle(h), Some(dictionary));
}
