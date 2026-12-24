//! The surface labels — the slope label (`AECC_SURFACE_SLOPE_LABEL`)
//! and the spot elevation label (`AECC_SURFACE_ELEVATION_LABEL`) —
//! read by their fields, written by their fields, and proven bit for
//! bit against the application-created records.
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
//! crate-built base did not carry). Those records are save churn the
//! writers do not write by name; what the capture shows as changed by
//! the two labels is the two label records themselves and the two
//! class-table entries — and those are what these checks prove bit
//! for bit (a label's rendered graphic-image cache, which the
//! application regenerates on open, is the one part of a label record
//! the writers do not reproduce, as with every label writer before).
#![cfg(feature = "civil")]

use acadrust::classes::civil::{
    add_spot_elevation_label, add_surface_slope_label, label_style, remove_spot_elevation_label,
    remove_surface_slope_label, set_spot_elevation_label_position, set_surface_slope_label_position, SurfaceLabel,
    SurfaceLabelKind,
};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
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
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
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

fn arch_of(doc: &acadrust::CadDocument, h: Handle) -> acadrust::classes::ToolsetEntity {
    let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!("entity {h:#x}") };
    match &x.data {
        ExtendedEntityData::Civil(a) => a.clone(),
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
            Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_TIN_SURFACE")
        )
    };
    for (handle, _, label) in &found {
        let refs = arch_of(&done, *handle).typed_handles();
        assert_eq!(refs.len(), if label.kind == SurfaceLabelKind::Slope { 5 } else { 8 });
        assert_eq!(refs[2].0, refs[4].0, "the surface named twice");
        assert!(surface(Handle::new(refs[2].0)), "the reference names a TIN surface");
        assert!(
            matches!(done.objects.get(&Handle::new(refs[3].0)), Some(ObjectType::Civil(a)) if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE"),
            "the style slot names a label style collector"
        );
        if label.kind == SurfaceLabelKind::SpotElevation {
            assert!(
                matches!(done.objects.get(&Handle::new(refs[7].0)), Some(ObjectType::Civil(a)) if a.dxf_name == "AECC_ROADWAYMARKER_STYLE"),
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

/// The records the writers write over the before drawing — from the
/// typed fields the done capture's records decode to, on the same
/// surface, styles and marker, at the capture's own handles — come
/// back bit for bit: each written record's class body re-encodes to
/// the capture's record's class body bits (run included), its
/// references and texts equal the capture's, and every written label
/// reads back through the reader with the values it was written from.
#[test]
fn the_written_records_reproduce_the_captured_records() {
    let Some(dir) = capture_dir() else { return };
    let before = read(&dir.join("L1_surface_labels.dwg"));
    let done = read(&dir.join("L1_surface_labels_done.dwg"));
    let captured = labels(&done);
    let [(slope_handle, _, slope), (spot_handle, _, spot)] = captured.as_slice() else {
        panic!("both labels");
    };
    // The capture's reference targets, read from its records (the
    // surface, the styles, the roadway marker style).
    let surface = Handle::new(arch_of(&done, *slope_handle).typed_handles()[2].0);
    let slope_style = Handle::new(arch_of(&done, *slope_handle).typed_handles()[3].0);
    let spot_style = Handle::new(arch_of(&done, *spot_handle).typed_handles()[3].0);
    let marker = Handle::new(arch_of(&done, *spot_handle).typed_handles()[7].0);
    let layer = {
        let Some(EntityType::Extended(x)) = done.get_entity(*slope_handle) else { panic!("slope entity") };
        x.common.layer.clone()
    };
    // The capture's label handles, so the written records sit at the
    // same identities and their reference encodings compare directly.
    let mut doc = before;
    doc.header.handle_seed = slope_handle.value();
    let written_slope = add_surface_slope_label(&mut doc, surface, slope_style, Some(&layer), slope).unwrap();
    let written_spot = add_spot_elevation_label(&mut doc, surface, spot_style, marker, Some(&layer), spot).unwrap();
    assert_eq!(written_slope, *slope_handle, "the slope label's identity");
    assert_eq!(written_spot, *spot_handle, "the spot elevation label's identity");

    let path = dir.join("rt_surface_labels_written.dwg");
    DwgWriter::write_to_file(&path, &doc).unwrap();
    let back = read(&path);
    if let Err(e) = std::fs::remove_file(&path) {
        eprintln!("the round-trip scratch file stayed: {e}");
    }
    let written = labels(&back);
    assert_eq!(written.len(), 2, "both written labels");
    // Class table: the written file carries both classes exactly as
    // the capture's save does.
    assert_eq!(class_entry(&back, "AECC_SURFACE_SLOPE_LABEL"), class_entry(&done, "AECC_SURFACE_SLOPE_LABEL"));
    assert_eq!(
        class_entry(&back, "AECC_SURFACE_ELEVATION_LABEL"),
        class_entry(&done, "AECC_SURFACE_ELEVATION_LABEL")
    );
    for ((handle, dxf, _), (o_handle, o_dxf, _)) in written.iter().zip(captured.iter()) {
        assert_eq!(handle, o_handle, "{dxf}: the identity");
        assert_eq!(dxf, o_dxf, "the class");
        // The class body — the record from its version word to its
        // close, references and texts excluded — re-encodes to the
        // capture's bits, bit for bit.
        let (_, start, end) = arch_of(&back, *handle).label_group_record_at().unwrap();
        let (_, ostart, oend) = arch_of(&done, *o_handle).label_group_record_at().unwrap();
        assert_eq!(end - start, oend - ostart, "{dxf}: the class body's bit width");
        let raw = arch_of(&back, *handle).raw_dwg_data.unwrap();
        let oraw = arch_of(&done, *o_handle).raw_dwg_data.unwrap();
        let mut mismatches = 0usize;
        for i in 0..(end - start) {
            let got = (raw[(start + i) / 8] >> (7 - (start + i) % 8)) & 1;
            let want = (oraw[(ostart + i) / 8] >> (7 - (ostart + i) % 8)) & 1;
            if got != want {
                mismatches += 1;
            }
        }
        assert_eq!(mismatches, 0, "{dxf}: the class body differs");
        // The references and texts, exactly as the capture carries
        // them.
        assert_eq!(
            arch_of(&back, *handle).typed_handles(),
            arch_of(&done, *o_handle).typed_handles(),
            "{dxf}: the references"
        );
        assert_eq!(
            arch_of(&back, *handle).decode().strings,
            arch_of(&done, *o_handle).decode().strings,
            "{dxf}: the texts"
        );
    }
    // The read-back rule: the written labels read back with the typed
    // values they were written from, through the named readers.
    assert_eq!(&written[0].2, slope, "the slope label reads back");
    assert_eq!(&written[1].2, spot, "the spot elevation label reads back");
    assert_eq!(written[0].2.kind, SurfaceLabelKind::Slope);
    assert_eq!(written[1].2.kind, SurfaceLabelKind::SpotElevation);
}

/// The writers refuse, by name, what the readers do not read: a
/// target that is not the class's TIN surface, a style that is not a
/// label style collector, a marker that is not the roadway marker
/// style, a label of the other class's kind, a style key that is not
/// the kind's own reference key, a non-finite anchor, and a class run
/// that is not in the reader's own byte form.
#[test]
fn the_writers_refuse_unreadable_forms() {
    let Some(dir) = capture_dir() else { return };
    let done = read(&dir.join("L1_surface_labels_done.dwg"));
    let captured = labels(&done);
    let [(slope_handle, _, slope), (_, _, spot)] = captured.as_slice() else { panic!("both labels") };
    let surface = Handle::new(arch_of(&done, *slope_handle).typed_handles()[2].0);
    let style = Handle::new(arch_of(&done, *slope_handle).typed_handles()[3].0);
    let marker = Handle::new(arch_of(&done, captured[1].0).typed_handles()[7].0);
    let mut doc = done;
    // A target that is not a TIN surface (the roadway marker style is
    // a dictionary object, never the class's entity).
    assert!(matches!(
        add_surface_slope_label(&mut doc, marker, style, None, slope),
        Err(acadrust::DxfError::Parse(_))
    ));
    // The roadway marker style is not a label style collector.
    assert!(matches!(
        add_surface_slope_label(&mut doc, surface, marker, None, slope),
        Err(acadrust::DxfError::Parse(_))
    ));
    // A spot elevation label whose marker is not the roadway marker
    // style (the style collector instead).
    assert!(matches!(
        add_spot_elevation_label(&mut doc, surface, style, style, None, spot),
        Err(acadrust::DxfError::Parse(_))
    ));
    // A label of the other class's kind: the slope form on the spot
    // elevation writer (the kinds' keys and reference streams differ).
    assert!(matches!(
        add_spot_elevation_label(&mut doc, surface, style, marker, None, slope),
        Err(acadrust::DxfError::Parse(_))
    ));
    // A style key that is not the kind's own reference key.
    let mut wrong_key = slope.clone();
    wrong_key.style_key = spot.style_key;
    assert!(matches!(
        add_surface_slope_label(&mut doc, surface, style, None, &wrong_key),
        Err(acadrust::DxfError::Parse(_))
    ));
    // A non-finite anchor.
    let mut nan = slope.clone();
    nan.anchor[1] = f64::NAN;
    assert!(matches!(
        add_surface_slope_label(&mut doc, surface, style, None, &nan),
        Err(acadrust::DxfError::Parse(_))
    ));
    // A class run whose last byte carries bits past its bit count.
    let mut padded = slope.clone();
    *padded.run.last_mut().unwrap() |= 1;
    assert!(matches!(
        add_surface_slope_label(&mut doc, surface, style, None, &padded),
        Err(acadrust::DxfError::Parse(_))
    ));
    // A class run that is not in the reader's own byte form.
    let mut short = slope.clone();
    short.run.pop();
    assert!(matches!(
        add_surface_slope_label(&mut doc, surface, style, None, &short),
        Err(acadrust::DxfError::Parse(_))
    ));
}

/// The edit pair's directory: the drawing the labels were added to
/// AFTER the labels and BEFORE the move (`L1_surface_labels_done.dwg`),
/// and the same drawing after the application's own move and delete
/// (`L1_surface_labels_done_1.dwg`) — the 2026-12-13 user-click pair's
/// second round (the user moved the slope label and deleted the spot
/// elevation label in one save). Set `SURFACELABELEDIT_CAP_DIR`; without
/// it these checks skip.
fn edit_capture_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("SURFACELABELEDIT_CAP_DIR").map(std::path::PathBuf::from)
}

/// The move the application saved is written in place: over the
/// pre-move drawing, `set_surface_slope_label_position` with the moved
/// anchor rewrites the slope label's record so its class body — the
/// anchor key, the class run's stored surface elevation included —
/// equals the application's moved record bit for bit, at the same
/// handle, with the references and texts carried; and the written
/// drawing re-reads with the moved anchor and the run's derived
/// elevation. The label's rendered graphic-image cache, which the
/// application regenerates on open, is the one part the crate does not
/// reproduce (as with every label writer).
#[test]
fn the_captured_move_is_written_in_place() {
    let Some(dir) = edit_capture_dir() else { return };
    let done = read(&dir.join("L1_surface_labels_done.dwg"));
    let moved = read(&dir.join("L1_surface_labels_done_1.dwg"));
    let captured = labels(&done);
    let [(slope_handle, _, slope), _] = captured.as_slice() else {
        panic!("both labels before the move");
    };
    let slope = slope.clone();
    let moved_handle = *slope_handle;
    let moved_labels = labels(&moved);
    let [(_, _, m_slope)] = moved_labels.as_slice() else {
        panic!("exactly the slope label survives the move");
    };
    // The capture's own facts: the slope label moved in place (same
    // handle, same record length), the spot elevation label deleted.
    let (_, ostart, oend) = arch_of(&moved, moved_labels[0].0).label_group_record_at().unwrap();
    let (_, bstart, bend) = arch_of(&done, moved_handle).label_group_record_at().unwrap();
    assert_eq!(oend - ostart, bend - bstart, "the moved record keeps its length");

    // The move, written by the writer over the pre-move drawing.
    let mut doc = done;
    set_surface_slope_label_position(&mut doc, moved_handle, m_slope.anchor).unwrap();
    let path = std::env::temp_dir().join(format!("rt_surface_move_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &doc).unwrap();
    let back = read(&path);
    if let Err(e) = std::fs::remove_file(&path) {
        eprintln!("the round-trip scratch file stayed: {e}");
    }
    let written = labels(&back);
    assert_eq!(written.len(), 2, "both labels stand; the spot delete is not this test's edit");
    let [(w_slope_handle, _, w_slope), _] = written.as_slice() else { panic!("both labels") };
    assert_eq!(*w_slope_handle, moved_handle, "the written move keeps the handle");
    assert_eq!(w_slope.anchor, m_slope.anchor, "the written anchor is the moved one");
    assert_ne!(w_slope.anchor, slope.anchor, "the anchor moved");
    // The class body — the record from its version word to its close —
    // equals the application's moved record bit for bit.
    let (_, wstart, wend) = arch_of(&back, *w_slope_handle).label_group_record_at().unwrap();
    assert_eq!(wend - wstart, oend - ostart, "the class body's bit width");
    let raw = arch_of(&back, *w_slope_handle).raw_dwg_data.unwrap();
    let oraw = arch_of(&moved, moved_labels[0].0).raw_dwg_data.unwrap();
    let mut mismatches = 0usize;
    for i in 0..(wend - wstart) {
        let got = (raw[(wstart + i) / 8] >> (7 - (wstart + i) % 8)) & 1;
        let want = (oraw[(ostart + i) / 8] >> (7 - (ostart + i) % 8)) & 1;
        if got != want {
            mismatches += 1;
        }
    }
    assert_eq!(mismatches, 0, "the moved record's class body differs");
    // The references and texts carry.
    assert_eq!(
        arch_of(&back, *w_slope_handle).typed_handles(),
        arch_of(&moved, moved_labels[0].0).typed_handles(),
        "the references"
    );
    assert_eq!(
        arch_of(&back, *w_slope_handle).decode().strings,
        arch_of(&moved, moved_labels[0].0).decode().strings,
        "the texts"
    );
}

/// The deletion the application saved is the record's removal and
/// nothing else: over the pre-delete drawing,
/// `remove_spot_elevation_label` leaves one slope label reading exactly
/// as before, no spot elevation label record or object at the removed
/// handle, and no other entity class's count moved.
#[test]
fn the_captured_delete_removes_the_record() {
    let Some(dir) = edit_capture_dir() else { return };
    let done = read(&dir.join("L1_surface_labels_done.dwg"));
    let captured = labels(&done);
    let [(slope_handle, _, slope), (spot_handle, _, _)] = captured.as_slice() else {
        panic!("both labels before the delete");
    };
    let slope = slope.clone();
    let mut doc = done;
    remove_spot_elevation_label(&mut doc, *spot_handle).unwrap();
    let path = std::env::temp_dir().join(format!("rt_surface_delete_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &doc).unwrap();
    let back = read(&path);
    if let Err(e) = std::fs::remove_file(&path) {
        eprintln!("the round-trip scratch file stayed: {e}");
    }
    let mut counts = std::collections::BTreeMap::new();
    for e in back.entities() {
        let dxf = match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => a.dxf_name.clone(),
                _ => continue,
            },
            _ => continue,
        };
        *counts.entry(dxf).or_insert(0u32) += 1;
    }
    let mut before_counts = std::collections::BTreeMap::new();
    for e in read(&dir.join("L1_surface_labels_done.dwg")).entities() {
        let dxf = match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => a.dxf_name.clone(),
                _ => continue,
            },
            _ => continue,
        };
        *before_counts.entry(dxf).or_insert(0u32) += 1;
    }
    // Every class's entity count stands except the deleted label's.
    let keys: Vec<_> = before_counts.keys().chain(counts.keys()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    for dxf in keys {
        let was = before_counts.get(dxf).copied().unwrap_or(0);
        let now = counts.get(dxf).copied().unwrap_or(0);
        if dxf == "AECC_SURFACE_ELEVATION_LABEL" {
            assert_eq!((was, now), (1, 0), "{dxf}: the deleted label's class");
        } else {
            assert_eq!(was, now, "{dxf}: no other class's count moved");
        }
    }
    // The surviving slope label reads exactly as before.
    assert_eq!(labels(&back).as_slice(), &[(*slope_handle, "AECC_SURFACE_SLOPE_LABEL".to_owned(), slope.clone())], "the slope label stands");
    // Nothing left behind: no object at the removed handle.
    assert!(!back.objects.contains_key(spot_handle), "no object at the deleted label's handle");
}

/// The edit writers refuse, by name, what the captures do not show and
/// the readers do not read: a handle that is not the class's record, a
/// non-finite anchor, an anchor outside the surface's triangles, an
/// edit on the other class's writer, a second removal of the same
/// label, and a removal of a record that is not a surface label.
#[test]
fn the_edit_writers_refuse_unreadable_forms() {
    let Some(dir) = edit_capture_dir() else { return };
    let done = read(&dir.join("L1_surface_labels_done.dwg"));
    let captured = labels(&done);
    let [(slope_handle, _, _), (spot_handle, _, _)] = captured.as_slice() else {
        panic!("both labels");
    };
    let mut doc = done;
    // A non-finite anchor.
    assert!(matches!(
        set_surface_slope_label_position(&mut doc, *slope_handle, [f64::NAN, 0.0]),
        Err(acadrust::DxfError::Parse(_))
    ));
    // The other class's writer on the slope label's handle.
    assert!(matches!(
        set_spot_elevation_label_position(&mut doc, *slope_handle, [298_600.0, 54_310.0]),
        Err(acadrust::DxfError::Parse(_))
    ));
    // An anchor outside the surface (far south of the surface's
    // extents, which the labels' anchors sit inside).
    assert!(matches!(
        set_surface_slope_label_position(&mut doc, *slope_handle, [0.0, 0.0]),
        Err(acadrust::DxfError::Parse(_))
    ));
    // A removal of a handle that is not a surface label (the surface
    // itself), on either remove writer.
    let surface = Handle::new(arch_of(&doc, *slope_handle).typed_handles()[2].0);
    assert!(matches!(
        remove_spot_elevation_label(&mut doc, surface),
        Err(acadrust::DxfError::Parse(_))
    ));
    assert!(matches!(
        remove_surface_slope_label(&mut doc, surface),
        Err(acadrust::DxfError::Parse(_))
    ));
    // A second removal of the same label.
    remove_spot_elevation_label(&mut doc, *spot_handle).unwrap();
    assert!(matches!(
        remove_spot_elevation_label(&mut doc, *spot_handle),
        Err(acadrust::DxfError::Parse(_))
    ));
}
