//! The corridor feature line labels — the records the application's
//! corridor feature line labeling creates — decode through the public
//! readers.
//!
//! The records: the corridor feature lines themselves
//! (`AECC_AUTO_CORRIDOR_FEATURE_LINE`, each the sole member of its own
//! site container, with its link code in the class text stream), the
//! general segment label the labeling hangs on one of them
//! (`AECC_GENERAL_SEGMENT_LABEL`, the figure-attached body form), and
//! the profile view's vertical geometry band label group the capture
//! also gained (`AECC_VERTICALGEOMETRYBAND_LABELGROUP`, the band group
//! family the section data bands share).
//!
//! Oracle: the 2026-12-13 corridor-label capture (the tutorial drawing
//! Corridor-5a before and after the labels were added through the
//! application's own commands), read from the directory named by
//! `CORRIDORLABELS_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{
    auto_corridor_feature_line_vertices, label_style, GeneralSegmentBody, SegmentLabelKind,
};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;

/// Every AEC entity of one drawing, by handle.
fn aec_entities(doc: &acadrust::CadDocument) -> Vec<(u64, acadrust::classes::ToolsetEntity)> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => Some((x.common.handle.value(), a.clone())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Per-class entity counts of one drawing.
fn census(doc: &acadrust::CadDocument) -> std::collections::BTreeMap<String, usize> {
    let mut counts = std::collections::BTreeMap::new();
    for (_, a) in aec_entities(doc) {
        *counts.entry(a.dxf_name).or_default() += 1;
    }
    counts
}

/// All records of one class, by handle.
fn of_class(doc: &acadrust::CadDocument, dxf: &str) -> Vec<(u64, acadrust::classes::ToolsetEntity)> {
    aec_entities(doc).into_iter().filter(|(_, a)| a.dxf_name == dxf).collect()
}

#[test]
fn the_census_gains_exactly_the_three_label_classes() {
    let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else {
        println!("CORRIDORLABELS_CAP_DIR not set — nothing to sweep");
        return;
    };
    let before = DwgReader::from_file(dir.join("L2_corridor_labels.dwg")).unwrap().read().unwrap();
    let after = DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg")).unwrap().read().unwrap();
    let (before, after) = (census(&before), census(&after));
    // The three gained classes, with their exact counts.
    let mut expected = before.clone();
    for (name, n) in [
        ("AECC_AUTO_CORRIDOR_FEATURE_LINE", 2),
        ("AECC_GENERAL_SEGMENT_LABEL", 1),
        ("AECC_VERTICALGEOMETRYBAND_LABELGROUP", 1),
    ] {
        assert_eq!(after.get(name), Some(&n), "{name} count in the after drawing");
        expected.insert(name.into(), n);
    }
    assert_eq!(after, expected, "no class count changes besides the labels");
}

#[test]
fn the_corridor_feature_lines_decode_by_their_fields() {
    let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let doc = DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg")).unwrap().read().unwrap();
    let corridor = of_class(&doc, "AECC_CORRIDOR");
    assert_eq!(corridor.len(), 1, "the drawing's one corridor");
    let lines = of_class(&doc, "AECC_AUTO_CORRIDOR_FEATURE_LINE");
    assert_eq!(lines.len(), 2, "the extraction's two records");
    let mut codes = Vec::new();
    for (h, a) in &lines {
        // The labeled entity's chain: each record's site container is a
        // new AECC_FEATURE_STYLE whose sole member is the record; its
        // topology edge carries the points.
        let container = a.auto_corridor_feature_line_container().expect("site container");
        let container = match doc.objects.get(&acadrust::types::Handle::new(container)) {
            Some(acadrust::objects::ObjectType::Civil(o)) => o,
            other => panic!("container {container:X} is {other:?}"),
        };
        assert_eq!(container.dxf_name, "AECC_FEATURE_STYLE");
        // The capture's containers do not reference their owner parcel
        // in the class body (the corpus's site containers do), so the
        // sole-member read is the record's own first body handle.
        let members: Vec<u64> = container.decode().handles.iter().copied().filter(|r| *r != 0).collect();
        assert_eq!(members, vec![*h], "the record is the container's sole member");
        let edge = a.auto_corridor_feature_line_edge().expect("site edge");
        let vertices = auto_corridor_feature_line_vertices(&doc, acadrust::types::Handle::new(*h)).expect("vertices");
        assert!(vertices.len() >= 2, "edge {edge} carries the traverse");
        // Name and link code (the label's text).
        let (name, code) = a.auto_corridor_feature_line_name_code().expect("name and code");
        assert_eq!(name, "Left", "the extraction's baseline side");
        assert!(!code.is_empty(), "the record carries a corridor point code");
        codes.push(code);
        // The extraction's references: the corridor, a feature line style.
        assert_eq!(a.auto_corridor_feature_line_corridor(), Some(corridor[0].0), "the corridor reference");
        assert!(a.auto_corridor_feature_line_style().is_some(), "the feature line style reference");
    }
    codes.sort();
    assert_eq!(codes, vec!["Daylight", "Daylight_Cut"], "the extraction's two link codes");
}

#[test]
fn the_general_label_decodes_onto_the_corridor_feature_line() {
    let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let doc = DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg")).unwrap().read().unwrap();
    let labels = of_class(&doc, "AECC_GENERAL_SEGMENT_LABEL");
    assert_eq!(labels.len(), 1, "the one label the capture added");
    let (h, a) = &labels[0];
    let label = a.segment_label().expect("the label decodes");
    assert_eq!(label.kind, SegmentLabelKind::General);
    assert_eq!(label.labeled, *h - 1, "the labeled record is the Daylight_Cut feature line");
    assert_eq!(label.self_reference, *h, "the record names itself");
    // The body is the figure-attached form; its anchor point sits on
    // the labeled feature line's traverse (the crate's own derivation
    // is verified bit for bit against it in
    // `create::general_segment_labels`' capture test).
    match a.general_segment_body().expect("the body decodes") {
        GeneralSegmentBody::FigureAttached(f) => {
            assert_eq!(f.revision, 2, "the attached record's revision");
            let points = auto_corridor_feature_line_vertices(
                &doc,
                acadrust::types::Handle::new(label.labeled),
            )
            .expect("the labeled feature line's vertices");
            let index = f.ratio.floor() as usize;
            assert!(index + 1 < points.len(), "the ratio's segment exists on the traverse");
        }
        other => panic!("the body is {other:?}, not the figure-attached form"),
    }
}

#[test]
fn the_vertical_geometry_band_group_decodes() {
    let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let doc = DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg")).unwrap().read().unwrap();
    let groups = of_class(&doc, "AECC_VERTICALGEOMETRYBAND_LABELGROUP");
    assert_eq!(groups.len(), 1, "the one band group the capture added");
    let (_, a) = &groups[0];
    let group = a.vertical_geometry_band_group().expect("the band group decodes");
    assert!(!group.labels.is_empty(), "the group carries labels");
    assert_eq!(group.words, (69, 1), "the band family's settings words");
    let views: Vec<u64> = of_class(&doc, "AECC_PROFILE_VIEW").into_iter().map(|(h, _)| h).collect();
    assert_eq!(views.len(), 2, "the drawing's profile views");
    for r in a.decode().handles.iter().filter(|r| **r != 0) {
        assert!(views.contains(r), "every reference names a profile view ({r:X} of {views:X?})");
    }
}

#[test]
fn the_label_style_kind_reads_through_label_style() {
    let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let doc = DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg")).unwrap().read().unwrap();
    let (_, label) = &of_class(&doc, "AECC_GENERAL_SEGMENT_LABEL")[0];
    let label = label.segment_label().unwrap();
    // Both collector styles of the label read through `label_style` —
    // the reader `add_new_label_style`'s kinds write. The kind these
    // styles belong to is the general family the corridor feature line
    // labels pick their styles from (`GeneralLink` and its siblings;
    // `create::label_style`'s zero-drawing test creates and reads back
    // every one of those kinds).
    for style in [label.label_style, label.alt_label_style] {
        let style = label_style(&doc, acadrust::types::Handle::new(style)).expect("the style reads");
        assert!(!style.components.is_empty(), "the style carries text components");
    }
}
