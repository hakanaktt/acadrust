//! `CadDocument::remove_layout`: a paper space tab goes with its viewports and what is drawn on it.

use acadrust::entities::{EntityType, Line};
use acadrust::objects::ObjectType;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};

fn tab_names(doc: &CadDocument) -> Vec<(i16, String)> {
    let mut tabs: Vec<(i16, String)> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) => Some((l.tab_order, l.name.clone())),
            _ => None,
        })
        .collect();
    tabs.sort();
    tabs
}

/// Model, plus "A", "B" and "C" as paper space tabs, with a line on B.
fn doc_with_tabs() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    for name in ["A", "B", "C"] {
        doc.add_layout(name).unwrap();
    }
    let mut line = Line::new();
    line.end = Vector3::new(5.0, 5.0, 0.0);
    doc.add_entity_to_layout(EntityType::Line(line), "B")
        .unwrap();
    doc
}

#[test]
fn the_tab_its_viewports_and_its_drawing_go_and_the_others_are_renumbered() {
    let mut doc = doc_with_tabs();
    let before = doc.entities().count();
    let record = doc
        .block_records
        .iter()
        .filter(|r| r.name.starts_with("*Paper_Space"))
        .count();

    let removed = doc.remove_layout("b").unwrap();
    assert_eq!(removed, 2, "its overall viewport and the line");
    assert_eq!(doc.entities().count(), before - 2);
    let tabs = tab_names(&doc);
    assert!(tabs.iter().all(|(_, n)| n != "B"), "{tabs:?}");
    let numbers: Vec<i16> = tabs.iter().map(|(t, _)| *t).collect();
    assert_eq!(
        numbers,
        (0..tabs.len() as i16).collect::<Vec<_>>(),
        "tab numbers close up: {tabs:?}"
    );
    assert_eq!(
        doc.block_records
            .iter()
            .filter(|r| r.name.starts_with("*Paper_Space"))
            .count(),
        record - 1
    );
    assert!(
        doc.block_records
            .iter()
            .filter(|r| r.name.starts_with("*Paper_Space"))
            .all(|r| {
                doc.objects
                    .values()
                    .any(|o| matches!(o, ObjectType::Layout(l) if l.block_record == r.handle))
            }),
        "no paper space block is left without its layout"
    );
}

#[test]
fn model_an_unknown_name_and_the_last_paper_space_tab_are_refused() {
    let mut doc = doc_with_tabs();
    let _ = doc.remove_layout("Model").unwrap_err();
    let _ = doc.remove_layout("NOPE").unwrap_err();
    let paper = |doc: &CadDocument| {
        tab_names(doc)
            .into_iter()
            .map(|(_, n)| n)
            .filter(|n| n != "Model")
            .collect::<Vec<_>>()
    };
    while paper(&doc).len() > 1 {
        let next = paper(&doc)[0].clone();
        doc.remove_layout(&next).unwrap();
    }
    let last = paper(&doc)[0].clone();
    let err = doc.remove_layout(&last).unwrap_err();
    assert!(err.to_string().contains("last paper space layout"), "{err}");
    assert!(tab_names(&doc).iter().any(|(_, n)| *n == last));
}

#[test]
fn removing_the_first_tab_and_writing_a_dwg_reads_back_the_rest() {
    let mut doc = doc_with_tabs();
    doc.remove_layout("A").unwrap();
    let path =
        std::env::temp_dir().join(format!("acadrust-remove-layout-{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &doc).unwrap();
    let read = DwgReader::from_file(&path).unwrap().read().unwrap();
    let _ = std::fs::remove_file(&path);
    let names: Vec<String> = tab_names(&read).into_iter().map(|(_, n)| n).collect();
    assert_eq!(
        names,
        tab_names(&doc)
            .into_iter()
            .map(|(_, n)| n)
            .collect::<Vec<_>>()
    );
    assert!(
        names.contains(&"B".to_string()) && !names.contains(&"A".to_string()),
        "{names:?}"
    );
    let on_b = read
        .entities()
        .filter(|e| matches!(e, EntityType::Line(_)))
        .count();
    assert_eq!(on_b, 1, "the line on B survived");
}

#[test]
fn removing_the_active_tab_names_the_next_record_paper_space() {
    let mut doc = doc_with_tabs();
    let active = doc.header.paper_space_block_handle;
    let name = doc
        .objects
        .values()
        .find_map(|o| match o {
            ObjectType::Layout(l) if l.block_record == active => Some(l.name.clone()),
            _ => None,
        })
        .unwrap();
    doc.remove_layout(&name).unwrap();
    let record = doc.block_records.get("*Paper_Space").expect("an active paper space record");
    assert_eq!(record.handle, doc.header.paper_space_block_handle);
}
