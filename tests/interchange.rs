//! Round trips through the neutral interchange scene: every writer, read back
//! with the matching reader.
#![cfg(feature = "import")]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use acadrust::io::interchange::{
    read_file, write_file, Format, Material, MeshData, Node, ReadOptions, Scene, TriangleGroup,
    UnitSource, UpAxis, IDENTITY,
};

fn temp_dir(name: &str) -> PathBuf {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    loop {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "acadrust-interchange-{}-{}-{}",
            name,
            std::process::id(),
            id
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => return dir,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => panic!("failed to create {}: {err}", dir.display()),
        }
    }
}

#[test]
fn temporary_directories_with_the_same_name_are_independent() {
    let first = temp_dir("isolation");
    let marker = first.join("marker");
    std::fs::write(&marker, b"first").unwrap();
    let second = temp_dir("isolation");
    assert_ne!(first, second);
    assert_eq!(std::fs::read(marker).unwrap(), b"first");
    std::fs::remove_dir_all(first).unwrap();
    std::fs::remove_dir_all(second).unwrap();
}

fn translation(x: f64, y: f64, z: f64) -> [f64; 16] {
    let mut m = IDENTITY;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

/// A box of `w × d × h` millimetres with its corner at the origin: 12 triangles.
fn box_mesh(name: &str, w: f64, d: f64, h: f64, material: usize) -> MeshData {
    let p = [
        [0.0, 0.0, 0.0],
        [w, 0.0, 0.0],
        [w, d, 0.0],
        [0.0, d, 0.0],
        [0.0, 0.0, h],
        [w, 0.0, h],
        [w, d, h],
        [0.0, d, h],
    ];
    let quads: [[u32; 4]; 6] = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let mut triangles = Vec::new();
    for q in quads {
        triangles.push([q[0], q[1], q[2]]);
        triangles.push([q[0], q[2], q[3]]);
    }
    MeshData {
        name: name.to_string(),
        positions: p.to_vec(),
        normals: Vec::new(),
        uvs: Vec::new(),
        groups: vec![TriangleGroup {
            material: Some(material),
            triangles,
        }],
    }
}

/// Cabinet (empty) > Door (box 600 × 18 × 720 at x 0) and Shelf (box at x 1000, z 300).
fn sample_scene() -> Scene {
    let mut scene = Scene::new(0.001, UpAxis::Z);
    scene
        .materials
        .push(Material::named("Oak", [0.6, 0.4, 0.2, 1.0]));
    scene
        .materials
        .push(Material::named("White", [0.9, 0.9, 0.9, 1.0]));
    scene
        .meshes
        .push(box_mesh("DoorMesh", 600.0, 18.0, 720.0, 0));
    scene
        .meshes
        .push(box_mesh("ShelfMesh", 564.0, 500.0, 18.0, 1));
    scene.nodes.push(Node {
        name: "Cabinet".into(),
        parent: None,
        local: translation(100.0, 0.0, 0.0),
        mesh: None,
    });
    scene.nodes.push(Node {
        name: "Door".into(),
        parent: Some(0),
        local: IDENTITY,
        mesh: Some(0),
    });
    scene.nodes.push(Node {
        name: "Shelf".into(),
        parent: Some(0),
        local: translation(1000.0, 0.0, 300.0),
        mesh: Some(1),
    });
    scene
}

fn expected_bounds() -> ([f64; 3], [f64; 3]) {
    ([100.0, 0.0, 0.0], [1664.0, 500.0, 720.0])
}

fn assert_bounds(scene: &Scene, label: &str) {
    let (min, max) = scene.bounds_mm_zup().expect("bounds");
    let (emin, emax) = expected_bounds();
    for axis in 0..3 {
        assert!(
            (min[axis] - emin[axis]).abs() < 0.01 && (max[axis] - emax[axis]).abs() < 0.01,
            "{label}: bounds {min:?} {max:?} expected {emin:?} {emax:?}"
        );
    }
}

fn node_names(scene: &Scene) -> Vec<String> {
    scene.nodes.iter().map(|node| node.name.clone()).collect()
}

fn material_names(scene: &Scene) -> Vec<String> {
    scene.materials.iter().map(|m| m.name.clone()).collect()
}

fn parent_name(scene: &Scene, child: &str) -> Option<String> {
    let node = scene.nodes.iter().find(|node| node.name == child)?;
    node.parent.map(|p| scene.nodes[p].name.clone())
}

fn round_trip(ext: &str) -> Scene {
    let dir = temp_dir(ext);
    let path = dir.join(format!("sample.{ext}"));
    write_file(&sample_scene(), &path).unwrap();
    read_file(&path, &ReadOptions::default()).unwrap()
}

#[test]
fn glb_round_trip_keeps_names_hierarchy_and_materials() {
    let back = round_trip("glb");
    assert_eq!(back.triangle_count(), 24);
    assert_bounds(&back, "glb");
    let names = node_names(&back);
    assert!(
        names.contains(&"Door".into()) && names.contains(&"Shelf".into()),
        "{names:?}"
    );
    assert_eq!(parent_name(&back, "Shelf").as_deref(), Some("Cabinet"));
    let materials = material_names(&back);
    assert!(materials.contains(&"Oak".into()) && materials.contains(&"White".into()));
    let oak = back.materials.iter().find(|m| m.name == "Oak").unwrap();
    assert!((oak.base_color[0] - 0.6).abs() < 1e-5);
    assert_eq!(back.up, UpAxis::Y);
}

#[test]
fn gltf_round_trip_writes_a_bin_beside_it() {
    let dir = temp_dir("gltf-bin");
    let path = dir.join("sample.gltf");
    write_file(&sample_scene(), &path).unwrap();
    assert!(dir.join("sample.bin").exists());
    let back = read_file(&path, &ReadOptions::default()).unwrap();
    assert_eq!(back.triangle_count(), 24);
    assert_bounds(&back, "gltf");
    assert_eq!(parent_name(&back, "Door").as_deref(), Some("Cabinet"));
}

#[test]
fn obj_round_trip_keeps_object_and_material_names() {
    let back = round_trip("obj");
    assert_eq!(back.triangle_count(), 24);
    assert_bounds(&back, "obj");
    let names = node_names(&back);
    assert!(
        names.contains(&"Door".into()) && names.contains(&"Shelf".into()),
        "{names:?}"
    );
    let materials = material_names(&back);
    assert!(materials.contains(&"Oak".into()) && materials.contains(&"White".into()));
}

#[test]
fn stl_round_trip_keeps_triangles_and_bounds() {
    let back = round_trip("stl");
    assert_eq!(back.triangle_count(), 24);
    assert_bounds(&back, "stl");
    assert_eq!(back.unit_source, UnitSource::Assumed);
}

#[test]
fn collada_round_trip_keeps_names_hierarchy_and_materials() {
    let back = round_trip("dae");
    assert_eq!(back.triangle_count(), 24);
    assert_bounds(&back, "dae");
    assert_eq!(parent_name(&back, "Shelf").as_deref(), Some("Cabinet"));
    let materials = material_names(&back);
    assert!(materials.contains(&"Oak".into()) && materials.contains(&"White".into()));
    assert_eq!(back.unit_source, UnitSource::File);
}

#[test]
fn fbx_round_trip_keeps_names_hierarchy_and_materials() {
    let back = round_trip("fbx");
    assert_eq!(back.triangle_count(), 24);
    assert_bounds(&back, "fbx");
    assert_eq!(parent_name(&back, "Shelf").as_deref(), Some("Cabinet"));
    let materials = material_names(&back);
    assert!(materials.contains(&"Oak".into()) && materials.contains(&"White".into()));
    let white = back.materials.iter().find(|m| m.name == "White").unwrap();
    assert!((white.base_color[1] - 0.9).abs() < 1e-4);
}

#[test]
fn every_format_converts_to_every_format() {
    let formats = ["glb", "gltf", "obj", "stl", "dae", "fbx"];
    for from in formats {
        let source = round_trip(from);
        for to in formats {
            let dir = temp_dir(&format!("{from}-to-{to}"));
            let path = dir.join(format!("out.{to}"));
            write_file(&source, &path).unwrap();
            let back = read_file(&path, &ReadOptions::default()).unwrap();
            assert_eq!(back.triangle_count(), 24, "{from} -> {to}");
            assert_bounds(&back, &format!("{from} -> {to}"));
        }
    }
}

#[test]
fn obj_reader_maps_objects_groups_and_usemtl() {
    let dir = temp_dir("obj-names");
    std::fs::write(
        dir.join("m.mtl"),
        "newmtl Steel\nKd 0.5 0.5 0.5\nPm 1.0\nPr 0.3\nnewmtl Glass\nKd 0.1 0.2 0.3\nd 0.25\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("m.obj"),
        "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nvn 0 0 1\nvt 0 0\n\
         o Handle\nusemtl Steel\nf 1/1/1 2/1/1 3/1/1\ng Pane\nusemtl Glass\nf 1 2 4\nf 1 3 4\n",
    )
    .unwrap();
    let scene = read_file(dir.join("m.obj"), &ReadOptions::default()).unwrap();
    assert_eq!(node_names(&scene), vec!["Handle", "Pane"]);
    assert_eq!(scene.triangle_count(), 3);
    let steel = scene.materials.iter().find(|m| m.name == "Steel").unwrap();
    assert!((steel.metallic - 1.0).abs() < 1e-6 && (steel.roughness - 0.3).abs() < 1e-6);
    let glass = scene.materials.iter().find(|m| m.name == "Glass").unwrap();
    assert!((glass.base_color[3] - 0.25).abs() < 1e-6);
    assert_eq!(scene.unit_source, UnitSource::Assumed);
}

#[test]
fn fallback_unit_applies_only_when_the_file_has_none() {
    let dir = temp_dir("units");
    write_file(&sample_scene(), &dir.join("s.stl")).unwrap();
    let options = ReadOptions {
        fallback_unit: Some(0.01),
        ..ReadOptions::default()
    };
    let scene = read_file(dir.join("s.stl"), &options).unwrap();
    assert_eq!(scene.unit_source, UnitSource::Option);
    let (_, max) = scene.bounds_mm_zup().unwrap();
    assert!((max[0] - 16640.0).abs() < 0.1, "{max:?}");
    // glTF says metres itself.
    write_file(&sample_scene(), &dir.join("s.glb")).unwrap();
    let scene = read_file(dir.join("s.glb"), &options).unwrap();
    assert_eq!(scene.unit_source, UnitSource::File);
    assert_bounds(&scene, "glb with fallback");
}

#[test]
fn malformed_input_is_an_error_not_a_panic() {
    let dir = temp_dir("bad");
    for (name, bytes) in [
        ("x.glb", &b"glTF\x02\x00\x00\x00\xff\xff"[..]),
        ("x.gltf", &b"{ not json"[..]),
        ("x.fbx", &b"Kaydara FBX Binary  \x00\x1a\x00"[..]),
        ("x.dae", &b"<COLLADA><library_geometries><geometry"[..]),
        (
            "x.stl",
            &b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0\n"[..],
        ),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        read_file(&path, &ReadOptions::default()).unwrap_err();
    }
    assert!(Format::from_path(Path::new("a.xyz")).is_none());
}

/// Structural GLB validation: accessors inside buffer views, views inside the
/// buffer, indices inside their vertex count, POSITION min / max present.
#[test]
fn written_glb_is_structurally_valid() {
    let dir = temp_dir("glb-valid");
    let path = dir.join("v.glb");
    let mut scene = sample_scene();
    scene.ensure_normals();
    write_file(&scene, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[0..4], b"glTF");
    let total = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    assert_eq!(total, bytes.len());
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(&bytes[16..20], b"JSON");
    assert_eq!(json_len % 4, 0);
    let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
    let bin_at = 20 + json_len;
    let bin_len = u32::from_le_bytes(bytes[bin_at..bin_at + 4].try_into().unwrap()) as usize;
    assert_eq!(&bytes[bin_at + 4..bin_at + 8], b"BIN\0");
    let bin = &bytes[bin_at + 8..bin_at + 8 + bin_len];
    assert_eq!(
        json["buffers"][0]["byteLength"].as_u64().unwrap() as usize,
        bin_len
    );
    let views = json["bufferViews"].as_array().unwrap();
    for view in views {
        let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let length = view["byteLength"].as_u64().unwrap() as usize;
        assert!(offset + length <= bin_len);
        assert_eq!(offset % 4, 0);
    }
    let accessors = json["accessors"].as_array().unwrap();
    for accessor in accessors {
        let view = &views[accessor["bufferView"].as_u64().unwrap() as usize];
        let count = accessor["count"].as_u64().unwrap() as usize;
        let size = match accessor["type"].as_str().unwrap() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            other => panic!("type {other}"),
        } * 4;
        let offset = accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        assert!(offset + count * size <= view["byteLength"].as_u64().unwrap() as usize);
    }
    for mesh in json["meshes"].as_array().unwrap() {
        for primitive in mesh["primitives"].as_array().unwrap() {
            let position =
                &accessors[primitive["attributes"]["POSITION"].as_u64().unwrap() as usize];
            assert!(position["min"].is_array() && position["max"].is_array());
            let vertices = position["count"].as_u64().unwrap() as u32;
            assert!(primitive["attributes"]["NORMAL"].is_u64());
            let indices = &accessors[primitive["indices"].as_u64().unwrap() as usize];
            assert_eq!(indices["componentType"].as_u64(), Some(5125));
            let view = &views[indices["bufferView"].as_u64().unwrap() as usize];
            let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
                + indices["byteOffset"].as_u64().unwrap_or(0) as usize;
            for i in 0..indices["count"].as_u64().unwrap() as usize {
                let at = start + i * 4;
                let index = u32::from_le_bytes(bin[at..at + 4].try_into().unwrap());
                assert!(index < vertices);
            }
        }
    }
    for node in json["nodes"].as_array().unwrap() {
        if let Some(children) = node["children"].as_array() {
            for child in children {
                assert!(
                    (child.as_u64().unwrap() as usize) < json["nodes"].as_array().unwrap().len()
                );
            }
        }
    }
}

#[test]
fn shared_mesh_instances_survive_glb() {
    let mut scene = sample_scene();
    scene.nodes.push(Node {
        name: "Door2".into(),
        parent: None,
        local: translation(0.0, 0.0, 1000.0),
        mesh: Some(0),
    });
    let dir = temp_dir("instances");
    let path = dir.join("i.glb");
    write_file(&scene, &path).unwrap();
    let back = read_file(&path, &ReadOptions::default()).unwrap();
    assert_eq!(back.triangle_count(), 36);
    assert_eq!(back.meshes.len(), 2);
}
