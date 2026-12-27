//! The catchment label's style kinds are covered.
//!
//! The catchment area label the application added over the capture's
//! catchment (2026-12-13 Grading-3 user-click round) uses the drawing's
//! own catchment area label style — its collector record reads through
//! [`label_style`](acadrust::classes::aec::civil::create::label_style) with
//! its one text component (the catchment's name property, a composed
//! format), and the `add_new_label_style` catalog carries the two
//! catchment label kinds (`CatchmentArea`, `CatchmentFlowSegment`) the
//! capture's two labels use.
//!
//! Reads the capture pair under `CATCHMENTLABELS_CAP_DIR`; runs only
//! when it is mounted.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{add_new_label_style, label_style, NewLabelKind};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::{CadDocument, DwgReader};

/// The drawing the application saved, from `CATCHMENTLABELS_CAP_DIR`.
fn done_drawing() -> Option<CadDocument> {
    let dir = std::env::var_os("CATCHMENTLABELS_CAP_DIR")?;
    let path = std::path::Path::new(&dir).join("L5_catchment_labels_done.dwg");
    if !path.exists() {
        return None;
    }
    Some(DwgReader::from_file(&path).unwrap().read().unwrap())
}

/// A fresh drawing for the create side.
fn fresh_drawing() -> CadDocument {
    let mut doc = CadDocument::new();
    doc.version = acadrust::types::DxfVersion::AC1032;
    acadrust::classes::aec::civil::create::ensure_civil(&mut doc).unwrap();
    doc
}

/// The capture's catchment area label's used style reads through
/// `label_style`: one text component whose contents carry the style's
/// composed property format (the catchment's name property), no line,
/// block, tick or arrow components.
#[test]
fn the_used_label_style_reads_with_its_text_component() {
    let Some(doc) = done_drawing() else { return };
    let style: u64 = doc
        .entities()
        .find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_CATCHMENTAREA_LABEL" => {
                    Some(a.typed_handles()[3].0)
                }
                _ => None,
            },
            _ => None,
        })
        .expect("the capture's catchment area label");
    let style = label_style(&doc, acadrust::types::Handle::new(style)).expect("the used style reads");
    assert_eq!(style.components.len(), 1, "one text component");
    assert!(style.components[0].contents.contains("<["), "the composed property format");
    assert!(style.lines.is_empty() && style.blocks.is_empty() && style.ticks.is_empty() && style.arrows.is_empty());
    // the format parses into typed parts
    let parts = acadrust::classes::aec::civil::parse_format(&style.components[0].contents);
    assert!(parts.iter().any(|p| matches!(p, acadrust::classes::aec::civil::LabelPart::Field { .. })));
}

/// The `add_new_label_style` catalog covers the two catchment label
/// kinds the capture's labels use: a style of each kind is created and
/// reads back through `label_style`.
#[test]
fn the_style_kind_catalog_covers_the_catchment_kinds() {
    for kind in [NewLabelKind::CatchmentArea, NewLabelKind::CatchmentFlowSegment] {
        let mut doc = fresh_drawing();
        let handle = add_new_label_style(&mut doc, kind, "CATCHMENT LABEL", |_| {}).expect("the kind is covered");
        let style = label_style(&doc, handle).expect("the created style reads");
        assert_eq!(style.components.len(), 1, "one text component of the kind's create form");
    }
}
