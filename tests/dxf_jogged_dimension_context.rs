//! A jogged (large radial) dimension's annotation context is written with
//! AutoCAD's class name and layout: the radial part (radius point, group 11)
//! under its own marker, then the large part (12, 13) under its marker.

use acadrust::objects::{
    DimContext, DimSubtype, ObjectContextData, ObjectContextKind, ObjectType,
};
use acadrust::types::{DxfVersion, Vector2, Vector3};
use acadrust::{CadDocument, DxfWriter, Handle};

fn pairs(bytes: &[u8]) -> Vec<(String, String)> {
    let lines: Vec<String> = String::from_utf8_lossy(bytes)
        .lines()
        .map(|l| l.trim().to_string())
        .collect();
    lines
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| (c[0].clone(), c[1].clone()))
        .collect()
}

fn jogged_context_dxf() -> Vec<(String, String)> {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let dim = DimContext {
        def_pt: Vector2::new(0.0, 0.0),
        is_def_textloc: false,
        text_rotation: 0.0,
        block: Handle::NULL,
        b293: false,
        dimtofl: false,
        dimosxd: false,
        dimatfit: false,
        dimtix: false,
        dimtmove: false,
        override_code: 0,
        has_arrow2: false,
        flip_arrow2: false,
        flip_arrow1: false,
        subtype: DimSubtype::RadialLarge {
            first_arc_pt: Vector3::new(11.0, 0.0, 0.0),
            ovr_center: Vector3::new(12.0, 0.0, 0.0),
            jog_point: Vector3::new(13.0, 0.0, 0.0),
        },
    };
    let handle = doc.allocate_handle();
    let leaf = ObjectContextData {
        handle,
        owner_handle: Handle::NULL,
        reactors: Vec::new(),
        xdictionary_handle: None,
        class_version: 4,
        has_file_to_extension_dictionary: false,
        uses_legacy_mleader_context_base: false,
        is_default: false,
        scale: Handle::NULL,
        kind: ObjectContextKind::Dim(dim),
    };
    doc.objects
        .insert(handle, ObjectType::ObjectContextData(Box::new(leaf)));
    pairs(&DxfWriter::new(&doc).write_to_vec().unwrap())
}

/// AutoCAD names the class ACDB_RADIMLRGOBJECTCONTEXTDATA_CLASS.
#[test]
fn jogged_context_has_autocads_class_name() {
    let text = jogged_context_dxf();
    assert!(
        text.iter()
            .any(|p| p.0 == "0" && p.1 == "ACDB_RADIMLRGOBJECTCONTEXTDATA_CLASS"),
        "class name not AutoCAD's"
    );
}

/// The radius point (11) sits under the radial marker, before the large marker.
#[test]
fn jogged_context_writes_radius_point_before_the_large_part() {
    let text = jogged_context_dxf();
    let leaf = text
        .iter()
        .position(|p| p.0 == "0" && p.1.starts_with("ACDB_RADIML"))
        .unwrap();
    let end = leaf + text[leaf + 1..].iter().position(|p| p.0 == "0").unwrap();
    let body = &text[leaf..=end];
    let at_marker = |name: &str| body.iter().position(|p| p.0 == "100" && p.1 == name);
    let radial = at_marker("AcDbRadialDimensionObjectContextData").expect("radial marker");
    let large = at_marker("AcDbRadialDimensionLargeObjectContextData").expect("large marker");
    let at = |code: &str| body.iter().position(|p| p.0 == code).unwrap_or(usize::MAX);
    assert!(radial < at("11"), "11 follows the radial marker");
    assert!(at("11") < large, "11 comes before the large marker");
    assert!(large < at("12") && at("12") < at("13"), "12, 13 follow the large marker");
}
