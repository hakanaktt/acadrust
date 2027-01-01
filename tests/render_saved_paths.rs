//! A path a drawing saved for an image, an underlay, an external reference
//! or a font is only followed inside the folders the caller listed, unless
//! `CompileOptions::follow_saved_paths` says the drawing is trusted: a path
//! that climbs out of them, an absolute one and a link that leaves them find
//! nothing by default.
#![cfg(all(feature = "render", not(target_arch = "wasm32")))]

use std::path::{Path, PathBuf};

use acadrust::entities::{EntityType, Insert, Line, RasterImage};
use acadrust::render::{compile, CompileOptions, Scene};
use acadrust::types::Vector3;
use acadrust::{BlockRecord, CadDocument, DxfWriter};

/// `root/listed` is the folder the caller lists; `root/secret.png` and
/// `root/outside/secret.dxf` lie beside it.
fn project(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "acadrust-saved-paths-{name}-{}",
        std::process::id()
    ));
    _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("listed").join("sub")).unwrap();
    std::fs::create_dir_all(root.join("outside")).unwrap();
    let picture = image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 10, 10, 255]));
    picture.save(root.join("secret.png")).unwrap();
    picture
        .save(root.join("listed").join("sub").join("logo.png"))
        .unwrap();
    let mut secret = CadDocument::new();
    secret
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 7.0, 0.0, 1.0, 7.0, 0.0,
        )))
        .unwrap();
    std::fs::write(
        root.join("outside").join("secret.dxf"),
        DxfWriter::new(&secret).write_to_vec().unwrap(),
    )
    .unwrap();
    root
}

fn listed(root: &Path) -> CompileOptions {
    CompileOptions {
        resource_dirs: vec![root.join("listed")],
        ..CompileOptions::default()
    }
}

fn with_image(path: &str) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::RasterImage(Box::new(RasterImage::new(
        path,
        Vector3::ZERO,
        2.0,
        2.0,
    ))))
    .unwrap();
    doc
}

fn with_xref(path: &str) -> CadDocument {
    let mut doc = CadDocument::new();
    let mut record = BlockRecord::new("attached");
    record.xref_path = path.to_string();
    record.flags.is_xref = true;
    doc.block_records.add(record).unwrap();
    doc.add_entity(EntityType::Insert(Box::new(Insert::new(
        "attached".to_string(),
        Vector3::ZERO,
    ))))
    .unwrap();
    doc
}

fn not_found(scene: &Scene) -> bool {
    scene
        .skipped
        .iter()
        .any(|entry| entry.reason.ends_with("was not found"))
}

#[test]
fn a_path_out_of_the_listed_folders_finds_nothing_by_default() {
    let root = project("default");
    let options = listed(&root);
    let absolute = root.join("secret.png");
    for path in [
        "../secret.png",
        r"sub\..\..\secret.png",
        &absolute.to_string_lossy(),
    ] {
        let scene = compile(&with_image(path), &options);
        assert!(scene.pictures.is_empty(), "{path} was read");
        assert!(not_found(&scene), "{path}: {:?}", scene.skipped);
    }
    let absolute = root.join("outside").join("secret.dxf");
    for path in ["../outside/secret.dxf", &absolute.to_string_lossy()] {
        let scene = compile(&with_xref(path), &options);
        assert!(scene.strokes.is_empty(), "{path} was read");
    }
    // What the folder holds is found as before: by the path from it, a `..`
    // that stays inside it, and the tail of a path of another machine.
    for path in [
        "sub/logo.png",
        r"sub\..\SUB\Logo.PNG",
        r"D:\Project\sub\logo.png",
        "/srv/logo.png",
    ] {
        let scene = compile(&with_image(path), &options);
        assert_eq!(
            scene.pictures.len(),
            usize::from(path != "/srv/logo.png"),
            "{path}"
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_listed_folders_finds_nothing_by_default() {
    let root = project("link");
    std::os::unix::fs::symlink(
        root.join("secret.png"),
        root.join("listed").join("linked.png"),
    )
    .unwrap();
    std::os::unix::fs::symlink(root.join("outside"), root.join("listed").join("far")).unwrap();
    let options = listed(&root);
    let scene = compile(&with_image("linked.png"), &options);
    assert!(scene.pictures.is_empty(), "the link was followed");
    assert!(not_found(&scene));
    let scene = compile(&with_xref("far/secret.dxf"), &options);
    assert!(scene.strokes.is_empty(), "the linked folder was entered");
    // A link that stays inside the folder is a file of it.
    std::os::unix::fs::symlink(
        root.join("listed").join("sub").join("logo.png"),
        root.join("listed").join("near.png"),
    )
    .unwrap();
    assert_eq!(compile(&with_image("near.png"), &options).pictures.len(), 1);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_trusted_drawing_is_read_where_its_paths_lead() {
    let root = project("trusted");
    let options = CompileOptions {
        follow_saved_paths: true,
        ..listed(&root)
    };
    let absolute = root.join("secret.png");
    for path in ["../secret.png", r"sub\..\..\secret.png", &absolute.to_string_lossy()] {
        assert_eq!(compile(&with_image(path), &options).pictures.len(), 1, "{path}");
    }
    let absolute = root.join("outside").join("secret.dxf");
    for path in ["../outside/secret.dxf", &absolute.to_string_lossy()] {
        assert_eq!(compile(&with_xref(path), &options).strokes.len(), 1, "{path}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("secret.png"), root.join("listed").join("linked.png")).unwrap();
        assert_eq!(compile(&with_image("linked.png"), &options).pictures.len(), 1);
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// An attachment found in a listed folder looks for its own attachments
/// from the folder it lies in, up to the listed folder and no further.
#[test]
fn a_nested_reference_is_looked_up_from_its_folder_inside_the_listed_ones() {
    let root = project("nested");
    let listed_dir = root.join("listed");
    let line = |y: f64| {
        let mut doc = CadDocument::new();
        doc.add_entity(EntityType::Line(Line::from_coords(0.0, y, 0.0, 1.0, y, 0.0)))
            .unwrap();
        doc
    };
    let save = |doc: &CadDocument, path: PathBuf| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, DxfWriter::new(doc).write_to_vec().unwrap()).unwrap();
    };
    // listed/a/first.dxf attaches ..\b\second.dxf (inside) and
    // ..\..\outside\secret.dxf (outside).
    let mut first = line(1.0);
    for (name, path) in [("inside", r"..\b\second.dxf"), ("escape", r"..\..\outside\secret.dxf")] {
        let mut record = BlockRecord::new(name);
        record.xref_path = path.to_string();
        record.flags.is_xref = true;
        first.block_records.add(record).unwrap();
        first
            .add_entity(EntityType::Insert(Box::new(Insert::new(name.to_string(), Vector3::ZERO))))
            .unwrap();
    }
    save(&first, listed_dir.join("a").join("first.dxf"));
    save(&line(2.0), listed_dir.join("b").join("second.dxf"));
    let rows = |scene: &Scene| {
        let mut rows: Vec<f64> = scene.strokes.iter().map(|stroke| stroke.points[0].y).collect();
        rows.sort_by(f64::total_cmp);
        rows
    };
    let host = with_xref(r"a\first.dxf");
    assert_eq!(rows(&compile(&host, &listed(&root))), [1.0, 2.0]);
    let trusted = CompileOptions {
        follow_saved_paths: true,
        ..listed(&root)
    };
    assert_eq!(rows(&compile(&host, &trusted)), [1.0, 2.0, 7.0]);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_file_over_the_size_limit_is_skipped_with_a_reason() {
    let root = project("limit");
    let size = std::fs::metadata(root.join("listed").join("sub").join("logo.png")).unwrap().len();
    let doc = with_image("sub/logo.png");
    let mut options = listed(&root);
    options.max_resource_bytes = size;
    assert_eq!(compile(&doc, &options).pictures.len(), 1);
    options.max_resource_bytes = size - 1;
    let scene = compile(&doc, &options);
    assert!(scene.pictures.is_empty());
    assert_eq!(
        scene.skipped[0].reason,
        format!("image file sub/logo.png is larger than the {} bytes that are read", size - 1)
    );
    // The same for the drawing of an external reference.
    let size = std::fs::metadata(root.join("outside").join("secret.dxf")).unwrap().len();
    std::fs::copy(root.join("outside").join("secret.dxf"), root.join("listed").join("part.dxf")).unwrap();
    options.max_resource_bytes = size - 1;
    let scene = compile(&with_xref("part.dxf"), &options);
    assert!(scene.strokes.is_empty());
    assert_eq!(
        scene.skipped[0].reason,
        format!("xref part.dxf is larger than the {} bytes that are read", size - 1)
    );
    std::fs::remove_dir_all(root).unwrap();
}
