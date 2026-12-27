//! The watershed label-style reference of a surface style, across the
//! captured five-stage `watershed` round (Civil 3D 2027, the mcpwshed
//! stages under `WSHED_CAP_DIR`; no captured byte ships in the tree):
//!
//! * the reference is the surface style's settings key `0x0F00B44D` —
//!   `Some(None)` while unassigned (P0; the application throws reading
//!   `LabelStyleName` then), the "Watershed B1" style after the P1
//!   assignment, the "Watershed B2" style from P2 on (the P2 switch,
//!   kept through the P3 plan-display-off and the P4 no-op);
//! * every stage's watershed style record has the captured extent and
//!   round-trips through the file writer with its bytes equal;
//! * switching the reference on a stage document moves that one slot
//!   and carries the rest of the record's class body bit for bit;
//! * a fresh document gets a surface style, a watershed label style and
//!   the reference between them from the crate alone, and reads both
//!   back from the written file.
//!
//! Runs when `WSHED_CAP_DIR` names the stage folder.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{add_new_label_style, add_tin_surface, default_surface_style, set_surface_watershed_label_style, NewLabelKind};
use acadrust::classes::ToolsetObject;
use acadrust::objects::ObjectType;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};

/// The codec builds no surfaces: the tests' engine (see `support/surface_engine.rs`).
mod engine_support {
    pub use acadrust::classes::aec::civil::{GridNodes, MergeKeep, Overlay, SurfaceEngine, TinBoundaryType, TinCrossingElevation, TinDefinition, TinOperation, Triangulation};
    pub use acadrust::types::{Vector2, Vector3};
    pub mod engine {
        use super::*;
        include!("support/surface_engine.rs");
    }
}

fn surface_engine() {
    acadrust::classes::aec::civil::set_surface_engine(&engine_support::engine::TEST_ENGINE);
}

/// The stage's surface style with a watershed reference to read: the
/// "Border & Contours" style every stage carries.
fn watershed_style(doc: &CadDocument) -> ToolsetObject {
    let found: Vec<&ToolsetObject> = doc.objects.values().filter_map(|o| match o {
        ObjectType::Civil(a) if a.dxf_name == "AECC_SURFACE_STYLE" && a.decode().strings.first().is_some_and(|s| s == "Border & Contours") => Some(a),
        _ => None,
    }).collect();
    assert_eq!(found.len(), 1, "exactly one Border & Contours surface style");
    found[0].clone()
}

/// The object at `handle` (the create path works from the handles the
/// crate's create calls return).
fn style_at(doc: &CadDocument, handle: Handle) -> ToolsetObject {
    match doc.objects.get(&handle) {
        Some(ObjectType::Civil(a)) => a.clone(),
        _ => panic!("no surface style at {handle:?}"),
    }
}

/// The record's main-stream bits, the extent included.
fn record_bits(a: &ToolsetObject) -> (usize, usize, Vec<bool>) {
    let (data, start, end) = a.main_stream().expect("the style record's main stream");
    let bits = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    (start, end, bits)
}

fn stage_doc(dir: &std::path::Path, stage: usize) -> CadDocument {
    let path = dir.join(format!("P{stage}_watershed_{stage}.dwg"));
    DwgReader::from_file(&path).expect("stage file opens").read().expect("stage file parses")
}

#[test]
fn the_stages_watershed_references_read_as_captured() {
    let Some(dir) = std::env::var_os("WSHED_CAP_DIR").map(std::path::PathBuf::from) else {
        println!("WSHED_CAP_DIR not set — nothing to sweep");
        return;
    };
    // (stage, expected reference, expected reference name)
    let want: &[(usize, Option<u64>, &str)] = &[
        (0, None, "(unassigned — the application throws reading LabelStyleName)"),
        (1, Some(0x1BE7), "Watershed B1"),
        (2, Some(0x1BE9), "Watershed B2"),
        (3, Some(0x1BE9), "Watershed B2"),
        (4, Some(0x1BE9), "Watershed B2"),
    ];
    let mut extents = Vec::new();
    let mut round_trips = 0usize;
    for &(stage, reference, name) in want {
        let doc = stage_doc(&dir, stage);
        let a = watershed_style(&doc);
        let (start, end, bits) = record_bits(&a);
        extents.push((stage, start, end));
        let got = a.surface_watershed_label_style();
        let got = match (got, reference) {
            (Some(None), None) => None,
            (Some(Some(h)), Some(want_h)) => {
                assert_eq!(h, want_h, "stage P{stage}: the reference handle");
                let target = doc.objects.get(&Handle::new(h)).expect("the referenced style is in the drawing");
                let ObjectType::Civil(t) = target else { panic!("the referenced style is an object") };
                let named = t.label_style_name().unwrap_or_default();
                assert_eq!(named, name, "stage P{stage}: the referenced style's name");
                Some((h, named))
            }
            (got, _) => panic!("stage P{stage}: the reference reads {got:?}, want {reference:?} ({name})"),
        };
        println!("P{stage}: watershed reference = {got:?}; record bits [{start},{end}) = {} bytes", (end - start).div_ceil(8));
        // The record round-trips: written to a file and read back, its
        // bytes — extent and class body — are equal.
        let path = std::env::temp_dir().join(format!("civil-wshed-round-p{stage}-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).expect("stage document writes");
        let back = DwgReader::from_file(&path).expect("round trip reopens").read().expect("round trip parses");
        std::fs::remove_file(&path).expect("round trip temp removed");
        let b = watershed_style(&back);
        let (bstart, bend, bbits) = record_bits(&b);
        assert_eq!((bstart, bend), (start, end), "stage P{stage}: the record's extent survives the round trip");
        assert_eq!(bbits, bits, "stage P{stage}: the record's bytes survive the round trip");
        assert_eq!(b.surface_watershed_label_style().unwrap(), got.map(|(h, _)| h), "stage P{stage}: the reference survives the round trip");
        round_trips += 1;
    }
    assert!(extents.windows(2).all(|w| w[0].1 == w[1].1 && w[0].2 == w[1].2), "every stage holds the record at the same extent");
    let (start, end) = (extents[0].1, extents[0].2);
    assert_eq!((start, end), (40, 13_297), "the captured record extent");
    assert_eq!(round_trips, 5, "every stage round-tripped");
    println!("5 stages: reference P0 unassigned, P1 Watershed B1, P2-P4 Watershed B2; extent [{start},{end}) bit-exact through the writer");
}

#[test]
fn switching_the_watershed_reference_carries_the_rest_of_the_record() {
    let Some(dir) = std::env::var_os("WSHED_CAP_DIR").map(std::path::PathBuf::from) else {
        println!("WSHED_CAP_DIR not set — nothing to switch");
        return;
    };
    let mut doc = stage_doc(&dir, 1);
    let a = watershed_style(&doc);
    let (start, _, before) = record_bits(&a);
    let b1 = a.surface_watershed_label_style().unwrap().expect("P1 holds Watershed B1");
    assert_eq!(b1, 0x1BE7, "P1 pins Watershed B1 before the switch");
    let b2 = 0x1BE9u64;
    // The P2 switch, applied in place: B1 to B2.
    set_surface_watershed_label_style(&mut doc, Handle::new(a.handle.value()), Handle::new(b2)).expect("the switch writes");
    let switched = doc.objects.get(&Handle::new(a.handle.value())).expect("the style stays");
    let ObjectType::Civil(s) = switched else { panic!("the style stays an object") };
    let (_, _, after) = record_bits(s);
    assert_eq!(after, before, "the class body carries bit for bit through the switch");
    assert_eq!(s.surface_watershed_label_style(), Some(Some(b2)), "the switch moved the reference");
    let target = doc.objects.get(&Handle::new(b2)).expect("B2 stays");
    let ObjectType::Civil(t) = target else { panic!("B2 stays an object") };
    assert_eq!(t.label_style_name().as_deref(), Some("Watershed B2"), "the switched reference names Watershed B2");
    // Unassigning — the slot returns to the application's P0 form.
    set_surface_watershed_label_style(&mut doc, Handle::new(a.handle.value()), Handle::new(0)).expect("the unassign writes");
    let un = doc.objects.get(&Handle::new(a.handle.value())).expect("the style stays");
    let ObjectType::Civil(u) = un else { panic!("the style stays an object") };
    let (_, _, cleared) = record_bits(u);
    assert_eq!(cleared, before, "the class body carries bit for bit through the unassign");
    assert_eq!(u.surface_watershed_label_style(), Some(None), "the unassigned form is the P0 form");
    println!("switch B1->B2 and unassign: record bits [{start},..) unchanged, reader agrees ({:?} then {:?})", Some(Some(b2)), Some(None::<u64>));
}

#[test]
fn a_fresh_document_gains_the_reference_from_the_crate_alone() {
    surface_engine();
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1032;
    let pts = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 1.0), Vector3::new(0.0, 10.0, 2.0)];
    add_tin_surface(&mut doc, "S", &pts, None).expect("the surface writes");
    let style = default_surface_style(&doc).expect("the fresh surface style");
    let label = add_new_label_style(&mut doc, NewLabelKind::SurfaceWatershed, "Watershed B1", |_| {}).expect("the watershed label style writes");
    set_surface_watershed_label_style(&mut doc, style, label).expect("the reference writes");
    let path = std::env::temp_dir().join(format!("civil-wshed-create-{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &doc).expect("the document writes");
    let back = DwgReader::from_file(&path).expect("the file reopens").read().expect("the file parses");
    std::fs::remove_file(&path).expect("the temp removed");
    let a = style_at(&back, style);
    assert_eq!(a.surface_watershed_label_style(), Some(Some(label.value())), "the written reference reads back");
    let target = back.objects.get(&Handle::new(label.value())).expect("the label style is in the file");
    let ObjectType::Civil(t) = target else { panic!("the label style is an object") };
    assert_eq!(t.label_style_name().as_deref(), Some("Watershed B1"), "the label style's name reads back");
    println!("fresh document: surface style {style:?}, watershed label style {label:?} \"Watershed B1\", reference reads back");
}
