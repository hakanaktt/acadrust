//! An external reference whose drawing is not among `CompileOptions::xref_files`
//! is looked up on disk in `CompileOptions::resource_dirs`, the way images and
//! underlays are: by its saved path from each folder, whatever its case and
//! separators, then by the tail of the path the folder holds.
#![cfg(all(feature = "render", not(target_arch = "wasm32")))]

use std::path::{Path, PathBuf};

use acadrust::entities::{EntityType, Insert, Line};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::types::Vector3;
use acadrust::{BlockRecord, CadDocument, DxfWriter};

/// A drawing with one line from (0,`y`) to (1,`y`).
fn drawing(y: f64) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, y, 0.0, 1.0, y, 0.0,
    )))
    .unwrap();
    doc
}

fn attach(doc: &mut CadDocument, name: &str, path: &str) {
    let mut record = BlockRecord::new(name);
    record.xref_path = path.to_string();
    record.flags.is_xref = true;
    doc.block_records.add(record).unwrap();
    doc.add_entity(EntityType::Insert(Box::new(Insert::new(
        name.to_string(),
        Vector3::ZERO,
    ))))
    .unwrap();
}

fn save(doc: &CadDocument, path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, DxfWriter::new(doc).write_to_vec().unwrap()).unwrap();
}

/// An empty folder of its own under the temporary folder.
fn project(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(name);
    _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn from_folder(dir: &Path) -> CompileOptions {
    CompileOptions {
        resource_dirs: vec![dir.to_path_buf()],
        ..CompileOptions::default()
    }
}

/// The y of every stroke, sorted.
fn rows(scene: &Scene) -> Vec<f64> {
    let mut rows: Vec<f64> = scene
        .strokes
        .iter()
        .map(|stroke| stroke.points[0].y)
        .collect();
    rows.sort_by(f64::total_cmp);
    rows
}

#[test]
fn an_xref_is_found_by_its_relative_path_whatever_its_case() {
    let root = project("acadrust-xref-disk-relative");
    save(&drawing(5.0), &root.join("Xref").join("Ground Floor.dwg"));
    let mut host = drawing(0.0);
    attach(&mut host, "REF", r".\xref\GROUND FLOOR.DWG");

    let scene = compile(&host, &from_folder(&root));
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    assert_eq!(rows(&scene), [0.0, 5.0]);

    // Without the folder the reference stays unresolved, as before.
    let scene = compile(&host, &CompileOptions::default());
    assert_eq!(rows(&scene), [0.0]);
    assert_eq!(scene.skipped.len(), 1);
    assert_eq!(scene.skipped[0].reason, "unresolved xref");
}

#[test]
fn an_xref_saved_with_a_path_of_another_machine_is_found_by_its_tail() {
    let root = project("acadrust-xref-disk-absolute");
    save(&drawing(5.0), &root.join("xref").join("Ground Floor.dwg"));
    let mut host = drawing(0.0);
    attach(
        &mut host,
        "REF",
        r"D:\Projects\Bridge\xref\Ground Floor.dwg",
    );

    let scene = compile(&host, &from_folder(&root));
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    assert_eq!(rows(&scene), [0.0, 5.0]);
}

#[test]
fn a_nested_xref_is_looked_up_from_the_folder_of_the_xref_that_attaches_it() {
    let root = project("acadrust-xref-disk-nested");
    let mut floor = drawing(5.0);
    attach(&mut floor, "GRID", r".\details\Grid.dwg");
    save(&floor, &root.join("xref").join("Floor.dwg"));
    save(
        &drawing(7.0),
        &root.join("xref").join("details").join("Grid.dwg"),
    );
    let mut host = drawing(0.0);
    attach(&mut host, "FLOOR", r"xref\Floor.dwg");

    let scene = compile(&host, &from_folder(&root));
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    assert_eq!(rows(&scene), [0.0, 5.0, 7.0]);
}

#[test]
fn a_supplied_file_wins_over_the_one_on_disk() {
    let root = project("acadrust-xref-disk-supplied");
    save(&drawing(5.0), &root.join("Floor.dwg"));
    let mut host = drawing(0.0);
    attach(&mut host, "FLOOR", "Floor.dwg");

    let mut options = from_folder(&root);
    options.xref_files.push((
        "floor.dwg".to_string(),
        DxfWriter::new(&drawing(9.0)).write_to_vec().unwrap(),
    ));
    let scene = compile(&host, &options);
    assert_eq!(rows(&scene), [0.0, 9.0]);
}

#[test]
fn an_unreadable_file_on_disk_is_reported() {
    let root = project("acadrust-xref-disk-unreadable");
    std::fs::write(root.join("Floor.dwg"), b"not a drawing").unwrap();
    let mut host = drawing(0.0);
    attach(&mut host, "FLOOR", "Floor.dwg");

    let scene = compile(&host, &from_folder(&root));
    assert_eq!(rows(&scene), [0.0]);
    assert_eq!(scene.skipped.len(), 1);
    assert!(
        scene.skipped[0]
            .reason
            .starts_with("xref Floor.dwg could not be read"),
        "{}",
        scene.skipped[0].reason
    );
}
