//! The surface labels — the slope label (`AECC_SURFACE_SLOPE_LABEL`)
//! and the spot elevation label (`AECC_SURFACE_ELEVATION_LABEL`) —
//! read by their fields, proven against the application-created
//! records.
//!
//! Oracle: the Civil 3D 2027 capture pair (2026-12-13): a crate-built
//! surface drawing before the labels (`L1_surface_labels.dwg`) and the
//! same drawing after the user added one slope label (style "Run over
//! Rise") and one spot elevation label (style "EL:100.00") through the
//! application's own commands (`L1_surface_labels_done.dwg`). Set
//! `SURFACELABELS_CAP_DIR` to the directory holding both files;
//! without it these checks skip.
//!
//! The application's own save of the drawing rewrites nearly every
//! record (a per-save state stamp, and the template defaults the
//! crate-built base did not carry). Those records are save churn, not
//! label work; the label-attributable changes the capture shows are
//! the two label records themselves and the two class-table entries —
//! and those are what these checks read.

use acadrust::classes::civil::{label_style, SurfaceLabel, SurfaceLabelKind};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::objects::ObjectType;
use acadrust::types::Handle;

fn capture_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("SURFACELABELS_CAP_DIR").map(std::path::PathBuf::from)
}

fn read(path: &std::path::Path) -> acadrust::CadDocument {
    DwgReader::from_file(path).unwrap().read().unwrap()
}

/// The drawing's surface label entities, in handle order, as
/// `(handle, dxf name, label)`.
fn labels(doc: &acadrust::CadDocument) -> Vec<(Handle, String, SurfaceLabel)> {
    let mut found = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(a) = &x.data else { continue };
        let Some(kind) = SurfaceLabelKind::of_dxf_name(&a.dxf_name) else { continue };
        let label = match kind {
            SurfaceLabelKind::Slope => a.surface_slope_label(),
            SurfaceLabelKind::SpotElevation => a.spot_elevation_label(),
        }
        .unwrap_or_else(|| panic!("{} decodes", a.dxf_name));
        found.push((x.common.handle, a.dxf_name.clone(), label));
    }
    found.sort_by_key(|(h, _, _)| h.value());
    found
}

/// The class-table entry of `dxf`, as `(application name, proxy
/// flags, is entity)`.
fn class_entry(doc: &acadrust::CadDocument, dxf: &str) -> Option<(String, u32, bool)> {
    let c = doc.classes.get_by_name(dxf)?;
    Some((c.application_name.clone(), u32::from(c.proxy_flags.0), c.is_an_entity))
}

fn arch_of(doc: &acadrust::CadDocument, h: Handle) -> acadrust::classes::arch::ArchEntityData {
    let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!("entity {h:#x}") };
    match &x.data {
        ExtendedEntityData::Arch(a) => a.clone(),
        _ => panic!("entity {h:#x} is not an arch entity"),
    }
}

/// The census the capture shows: the before drawing holds no surface
/// label and no class entries for the two classes; the done drawing
/// holds one slope label and one spot elevation label, and its class
/// table carries both classes as 0x37D-flagged entities of the
/// application's AeccLand module.
#[test]
fn the_capture_counts_the_two_classes() {
    let Some(dir) = capture_dir() else { return };
    let before = read(&dir.join("L1_surface_labels.dwg"));
    let done = read(&dir.join("L1_surface_labels_done.dwg"));
    assert!(labels(&before).is_empty(), "the before drawing holds no surface labels");
    assert!(class_entry(&before, "AECC_SURFACE_SLOPE_LABEL").is_none());
    assert!(class_entry(&before, "AECC_SURFACE_ELEVATION_LABEL").is_none());
    let found = labels(&done);
    assert_eq!(found.len(), 2, "the done drawing holds both labels");
    assert_eq!(found[0].1, "AECC_SURFACE_SLOPE_LABEL");
    assert_eq!(found[1].1, "AECC_SURFACE_ELEVATION_LABEL");
    let module = "AeccLand130|Product Desc: Autodesk Civil 3D |Company: Autodesk,Inc. |WEB Address: www.autodesk.com";
    assert_eq!(
        class_entry(&done, "AECC_SURFACE_SLOPE_LABEL"),
        Some((module.into(), 0x37D, true)),
        "the slope label's class entry"
    );
    assert_eq!(
        class_entry(&done, "AECC_SURFACE_ELEVATION_LABEL"),
        Some((module.into(), 0x37D, true)),
        "the spot elevation label's class entry"
    );
}

/// Both records decode by their fields: the anchor point, the kind's
/// own reference key, the settings, the override blocks and the class
/// run's recorded width; each record's references name the surface
/// (soft and hard), the label style (hard) and — the spot elevation
/// label — the roadway marker style (hard); and the styles the labels
/// name read through `label_style`.
#[test]
fn the_captured_records_decode_by_their_fields() {
    let Some(dir) = capture_dir() else { return };
    let done = read(&dir.join("L1_surface_labels_done.dwg"));
    let found = labels(&done);
    let [(slope_handle, _, slope), (spot_handle, _, spot)] = found.as_slice() else {
        panic!("both labels");
    };
    // The typed values the application stored.
    for label in [slope, spot] {
        assert!(label.anchor.iter().all(|v| v.is_finite()), "a finite anchor");
        assert!(label.anchor[0] > 0.0 && label.anchor[1] > 0.0, "the anchor is a drawing point");
        assert_eq!(label.style_key, label.kind.style_key(), "the kind's own reference key");
        assert_eq!(label.doubles, [0.0, 0.0, 0.025, 0.05], "the settings doubles");
        assert_eq!(label.stagger, 0, "no stagger");
        assert_eq!(label.run_bits, 199, "the class run's recorded width");
        assert_eq!(label.run.len(), 25, "the class run's byte form");
        assert_eq!(label.guid, [0; 16], "no guid bytes");
    }
    assert_eq!(slope.words, (124, 1), "the slope record's settings words");
    assert!(slope.overrides.is_empty(), "the slope label was not dragged");
    assert_eq!(spot.words, (77, 1), "the spot elevation record's settings words");
    assert_eq!(spot.overrides.len(), 1, "the spot elevation label carries its drag");
    // The references: the surface soft and hard, the style hard; the
    // spot elevation label adds the roadway marker style hard.
    let surface = |h: Handle| {
        matches!(
            done.get_entity(h),
            Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_TIN_SURFACE")
        )
    };
    for (handle, _, label) in &found {
        let refs = arch_of(&done, *handle).typed_handles();
        assert_eq!(refs.len(), if label.kind == SurfaceLabelKind::Slope { 5 } else { 8 });
        assert_eq!(refs[2].0, refs[4].0, "the surface named twice");
        assert!(surface(Handle::new(refs[2].0)), "the reference names a TIN surface");
        assert!(
            matches!(done.objects.get(&Handle::new(refs[3].0)), Some(ObjectType::Arch(a)) if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE"),
            "the style slot names a label style collector"
        );
        if label.kind == SurfaceLabelKind::SpotElevation {
            assert!(
                matches!(done.objects.get(&Handle::new(refs[7].0)), Some(ObjectType::Arch(a)) if a.dxf_name == "AECC_ROADWAYMARKER_STYLE"),
                "the marker slot names the roadway marker style"
            );
        }
    }
    // The styles the capture's labels name read through `label_style`
    // (the style kind's own reader; the surface kinds are among
    // add_new_label_style's kinds, #1208's 60).
    let slope_style = Handle::new(arch_of(&done, *slope_handle).typed_handles()[3].0);
    let spot_style = Handle::new(arch_of(&done, *spot_handle).typed_handles()[3].0);
    assert!(label_style(&done, slope_style).is_some(), "the slope label's style reads");
    assert!(label_style(&done, spot_style).is_some(), "the spot elevation label's style reads");
}
