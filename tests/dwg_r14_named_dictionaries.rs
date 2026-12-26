//! AutoCAD's own R14 save keeps every dictionary of the named object dictionary, those of later versions too: the
//! layouts, page setups, plot styles, materials, colors and visual styles. Without `ACAD_LAYOUT` its AUDIT finds
//! every paper space layout missing from the layout dictionary (three errors for each).

use acadrust::objects::{Dictionary, ObjectType, PlotSettings};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn through_dwg(document: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(document).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn root(document: &CadDocument) -> &Dictionary {
    match document
        .objects
        .get(&document.header.named_objects_dict_handle)
    {
        Some(ObjectType::Dictionary(dictionary)) => dictionary,
        _ => panic!("the named object dictionary"),
    }
}

/// An R2018 drawing with two further layouts and a named page setup, as read from its file.
fn modern() -> (CadDocument, Handle) {
    let mut document = CadDocument::with_version(DxfVersion::AC1032);
    document.add_layout("Second").unwrap();
    document.add_layout("Third").unwrap();
    let setups = root(&document).get("ACAD_PLOTSETTINGS").unwrap();
    let handle = document.allocate_handle();
    let mut setup = PlotSettings::new("Draft");
    (setup.handle, setup.owner) = (handle, setups);
    document
        .objects
        .insert(handle, ObjectType::PlotSettings(Box::new(setup)));
    match document.objects.get_mut(&setups) {
        Some(ObjectType::Dictionary(dictionary)) => dictionary.add_entry("Draft", handle),
        _ => panic!("the dictionary of the page setups"),
    }
    (through_dwg(&document), handle)
}

/// The entries of the named object dictionary with these names, in its order.
fn named(document: &CadDocument) -> Vec<(String, Handle)> {
    let names = [
        "ACAD_LAYOUT",
        "ACAD_PLOTSETTINGS",
        "ACAD_PLOTSTYLENAME",
        "ACAD_MATERIAL",
        "ACAD_COLOR",
        "ACAD_VISUALSTYLE",
    ];
    let mut entries = root(document).entries.clone();
    entries.retain(|entry| names.contains(&entry.0.as_str()));
    entries
}

/// The reader puts a missing `ACAD_LAYOUT` back, but at the end: the order shows whether the file had it.
#[test]
fn an_r14_save_keeps_the_named_dictionaries() {
    let (mut document, _) = modern();
    let wanted = named(&document);
    assert_eq!(wanted.len(), 6);
    document.version = DxfVersion::AC1014;
    assert_eq!(named(&through_dwg(&document)), wanted);
}

#[test]
fn an_r14_save_keeps_a_named_page_setup() {
    let (mut document, setup) = modern();
    assert!(document.objects.contains_key(&setup));
    document.version = DxfVersion::AC1014;
    match through_dwg(&document).objects.get(&setup) {
        Some(ObjectType::PlotSettings(found)) => assert_eq!(found.page_name, "Draft"),
        other => panic!("the page setup is lost: {other:?}"),
    }
}
