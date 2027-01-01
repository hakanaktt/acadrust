//! GLB (binary glTF 2.0) export of 3D solids and meshes.
//!
//! Every fixture is built in the test from the crate's own ACIS primitive
//! builders, a polyface mesh, and a block insert. No external drawing files.
#![cfg(all(feature = "export", feature = "import"))]

use std::collections::HashMap;

use acadrust::entities::acis::primitives;
use acadrust::entities::{
    AcisData, BoundaryEdge, BoundaryPath, EntityType, Face3D, Hatch, Insert, Line, PolyfaceMesh,
    PolylineEdge, Solid3D, Text,
};
use acadrust::io::export::gltf::{
    assemble_glb, export_document, export_document_by_entity, gltf_translation, scene_to_glb,
    AssemblyNode, GlbExport, GlbOptions, SceneGlbOptions,
};
use acadrust::io::import::gltf::GltfImporter;
use acadrust::render::{compile, CompileOptions, StandardVisualStyle, VisualStyleRequest};
use acadrust::tables::{BlockRecord, Layer, TableEntry};
use acadrust::types::{Color, Transparency, Vector2, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;
use serde_json::Value;

const MAGIC_GLTF: u32 = 0x4654_6C67;
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

// ---------------------------------------------------------------- fixture

fn add_layer(doc: &mut CadDocument, name: &str, color: Color) {
    let mut layer = Layer::new(name);
    layer.color = color;
    doc.layers.add(layer).unwrap();
}

fn solid(sat: acadrust::entities::acis::SatDocument, layer: &str) -> Solid3D {
    let mut solid = Solid3D::new();
    solid.acis_data = AcisData::from_sat_document(&sat);
    solid.common.layer = layer.to_string();
    solid.common.color = Color::ByLayer;
    solid
}

/// A box as a polyface mesh, six quads, `min` to `max`.
fn polyface_box(min: [f64; 3], max: [f64; 3], layer: &str) -> PolyfaceMesh {
    let mut mesh = PolyfaceMesh::new();
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    for (x, y, z) in [
        (x0, y0, z0),
        (x1, y0, z0),
        (x1, y1, z0),
        (x0, y1, z0),
        (x0, y0, z1),
        (x1, y0, z1),
        (x1, y1, z1),
        (x0, y1, z1),
    ] {
        mesh.add_vertex_xyz(x, y, z);
    }
    for [a, b, c, d] in [
        [1, 4, 3, 2],
        [5, 6, 7, 8],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 4, 8, 7],
        [4, 1, 5, 8],
    ] {
        mesh.add_quad(a, b, c, d);
    }
    mesh.common.layer = layer.to_string();
    mesh
}

const CYLINDER_RADIUS: f64 = 10.0;

/// Millimetre, Z-up drawing of a small cabinet.
///
/// | Layer | Content | Colour | Triangles |
/// |-------|---------|--------|-----------|
/// | Carcass | box 600 x 560 x 720 | ACI 1 (layer) | 12 |
/// | Carcass | box 600 x 560 x 40 (top) | RGB 10,20,30 (entity) | 12 |
/// | Handles | cylinder r10 h100 | RGB 200,180,40 (layer) | tolerance |
/// | Panel | polyface box, 6 quads | ACI 3 | 12 |
/// | Appliance | insert of block UNIT (box on layer 0) | ACI 5 | 12 |
/// | Glass | box, 50 % transparent | ACI 4 | 12 |
/// | Annotation | hatch, text, line far away | ACI 2 | none |
///
/// Extents of the 3D content: x 0..905, y -30..580, z 0..760.
/// `$INSBASE` is (100, 200, 0).
fn cabinet() -> CadDocument {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    doc.header.model_space_insertion_base = Vector3::new(100.0, 200.0, 0.0);
    add_layer(&mut doc, "Carcass", Color::Index(1));
    add_layer(
        &mut doc,
        "Handles",
        Color::Rgb {
            r: 200,
            g: 180,
            b: 40,
        },
    );
    add_layer(&mut doc, "Panel", Color::Index(3));
    add_layer(&mut doc, "Appliance", Color::Index(5));
    add_layer(&mut doc, "Glass", Color::Index(4));
    add_layer(&mut doc, "Annotation", Color::Index(2));

    doc.add_entity(EntityType::Solid3D(Box::new(solid(
        primitives::build_box([300.0, 280.0, 360.0], 600.0, 560.0, 720.0),
        "Carcass",
    ))))
    .unwrap();

    let mut top = solid(
        primitives::build_box([300.0, 280.0, 740.0], 600.0, 560.0, 40.0),
        "Carcass",
    );
    top.common.color = Color::Rgb {
        r: 10,
        g: 20,
        b: 30,
    };
    doc.add_entity(EntityType::Solid3D(Box::new(top))).unwrap();

    doc.add_entity(EntityType::Solid3D(Box::new(solid(
        primitives::build_cylinder([300.0, -20.0, 600.0], CYLINDER_RADIUS, 100.0),
        "Handles",
    ))))
    .unwrap();

    doc.add_entity(EntityType::PolyfaceMesh(Box::new(polyface_box(
        [0.0, 560.0, 0.0],
        [600.0, 580.0, 720.0],
        "Panel",
    ))))
    .unwrap();

    // Block UNIT holds a 100 mm box on layer 0, which takes the insert's layer.
    let mut record = BlockRecord::new("UNIT");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    let mut unit_box = solid(
        primitives::build_box([0.0, 0.0, 50.0], 100.0, 100.0, 100.0),
        "0",
    );
    unit_box.common.owner_handle = block;
    doc.add_entity(EntityType::Solid3D(Box::new(unit_box))).unwrap();
    let mut insert = Insert::new("UNIT", Vector3::new(700.0, 100.0, 0.0));
    insert.common.layer = "Appliance".to_string();
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();

    let mut glass = solid(
        primitives::build_box([900.0, 280.0, 360.0], 10.0, 560.0, 720.0),
        "Glass",
    );
    glass.common.transparency = Transparency::from_percent(0.5);
    doc.add_entity(EntityType::Solid3D(Box::new(glass))).unwrap();

    // 2D content far outside the 3D extents. None of it may reach the GLB.
    let mut hatch = Hatch::solid();
    let mut path = BoundaryPath::new();
    path.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        vec![
            Vector2::new(3000.0, 3000.0),
            Vector2::new(4000.0, 3000.0),
            Vector2::new(3000.0, 4000.0),
        ],
        true,
    )));
    hatch.paths.push(path);
    hatch.common.layer = "Annotation".to_string();
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();

    let mut text = Text::with_value("W600", Vector3::new(5000.0, 5000.0, 0.0));
    text.height = 50.0;
    text.common.layer = "Annotation".to_string();
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();

    let mut line = Line::from_coords(-5000.0, -5000.0, 0.0, 6000.0, 6000.0, 3000.0);
    line.common.layer = "Annotation".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();

    doc
}

// ---------------------------------------------------------------- GLB reader

struct Glb {
    json: Value,
    bin: Vec<u8>,
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

/// Checks the container layout and returns the two chunks.
fn parse_glb(bytes: &[u8]) -> Glb {
    assert!(bytes.len() >= 28, "GLB is too short: {} bytes", bytes.len());
    assert_eq!(u32_at(bytes, 0), MAGIC_GLTF, "magic");
    assert_eq!(u32_at(bytes, 4), 2, "version");
    assert_eq!(u32_at(bytes, 8) as usize, bytes.len(), "declared length");
    assert_eq!(bytes.len() % 4, 0, "file length is 4-byte aligned");

    let json_length = u32_at(bytes, 12) as usize;
    assert_eq!(u32_at(bytes, 16), CHUNK_JSON, "first chunk is JSON");
    assert_eq!(json_length % 4, 0, "JSON chunk is padded to 4 bytes");
    let json_bytes = &bytes[20..20 + json_length];
    let trimmed = json_bytes
        .iter()
        .rposition(|byte| *byte != b' ')
        .map(|last| &json_bytes[..=last])
        .unwrap_or(json_bytes);
    assert!(
        json_bytes[trimmed.len()..].iter().all(|byte| *byte == b' '),
        "JSON padding is spaces"
    );
    let json: Value = serde_json::from_slice(trimmed).expect("JSON chunk parses");
    assert_eq!(json["asset"]["version"], "2.0");

    let bin_header = 20 + json_length;
    if json.get("buffers").is_none() {
        // A GLB without geometry has no buffer, so no BIN chunk either.
        assert_eq!(bin_header, bytes.len(), "no BIN chunk without a buffer");
        return Glb {
            json,
            bin: Vec::new(),
        };
    }
    let bin_length = u32_at(bytes, bin_header) as usize;
    assert_eq!(
        u32_at(bytes, bin_header + 4),
        CHUNK_BIN,
        "second chunk is BIN"
    );
    assert_eq!(bin_length % 4, 0, "BIN chunk is padded to 4 bytes");
    assert_eq!(
        bin_header + 8 + bin_length,
        bytes.len(),
        "no bytes after the BIN chunk"
    );
    let bin = bytes[bin_header + 8..].to_vec();
    let declared = json["buffers"][0]["byteLength"].as_u64().unwrap() as usize;
    assert!(
        declared <= bin.len() && bin.len() - declared < 4,
        "buffer length"
    );
    assert!(
        json["buffers"][0].get("uri").is_none(),
        "GLB buffer has no uri"
    );
    Glb { json, bin }
}

impl Glb {
    fn accessor(&self, index: u64) -> &Value {
        &self.json["accessors"][index as usize]
    }

    fn view_bytes(&self, accessor: &Value) -> &[u8] {
        let view = &self.json["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
            + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        let length = view["byteLength"].as_u64().unwrap() as usize;
        assert!(view.get("byteStride").is_none(), "tightly packed views");
        &self.bin[start..start + length]
    }

    fn floats(&self, index: u64, width: usize) -> Vec<Vec<f32>> {
        let accessor = self.accessor(index);
        assert_eq!(accessor["componentType"], 5126, "float accessor");
        let count = accessor["count"].as_u64().unwrap() as usize;
        let bytes = self.view_bytes(accessor);
        (0..count)
            .map(|item| {
                (0..width)
                    .map(|lane| {
                        let at = (item * width + lane) * 4;
                        f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
                    })
                    .collect()
            })
            .collect()
    }

    fn indices(&self, index: u64) -> Vec<u32> {
        let accessor = self.accessor(index);
        let count = accessor["count"].as_u64().unwrap() as usize;
        let bytes = self.view_bytes(accessor);
        match accessor["componentType"].as_u64().unwrap() {
            5123 => (0..count)
                .map(|item| u16::from_le_bytes([bytes[item * 2], bytes[item * 2 + 1]]) as u32)
                .collect(),
            5125 => (0..count).map(|item| u32_at(bytes, item * 4)).collect(),
            other => panic!("unexpected index component type {other}"),
        }
    }

    fn primitives(&self) -> Vec<&Value> {
        let meshes = self.json["meshes"].as_array().expect("meshes");
        assert_eq!(meshes.len(), 1, "one mesh");
        meshes[0]["primitives"].as_array().unwrap().iter().collect()
    }

    fn material(&self, primitive: &Value) -> &Value {
        &self.json["materials"][primitive["material"].as_u64().unwrap() as usize]
    }

    fn primitive_named(&self, name: &str) -> &Value {
        self.primitives()
            .into_iter()
            .find(|primitive| self.material(primitive)["name"] == name)
            .unwrap_or_else(|| panic!("no primitive with material {name}"))
    }

    fn triangles_of(&self, primitive: &Value) -> usize {
        let count = self.accessor(primitive["indices"].as_u64().unwrap())["count"]
            .as_u64()
            .unwrap() as usize;
        assert_eq!(count % 3, 0);
        count / 3
    }

    fn triangles_named(&self, name: &str) -> usize {
        self.triangles_of(self.primitive_named(name))
    }

    fn total_triangles(&self) -> usize {
        self.primitives()
            .into_iter()
            .map(|primitive| self.triangles_of(primitive))
            .sum()
    }

    fn materials_by_name(&self) -> HashMap<String, &Value> {
        self.json["materials"]
            .as_array()
            .unwrap()
            .iter()
            .map(|material| (material["name"].as_str().unwrap().to_string(), material))
            .collect()
    }

    /// Bounds of every POSITION accessor, from the vertex data itself.
    fn position_bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for primitive in self.primitives() {
            let positions = self.floats(primitive["attributes"]["POSITION"].as_u64().unwrap(), 3);
            for point in positions {
                for axis in 0..3 {
                    min[axis] = min[axis].min(point[axis]);
                    max[axis] = max[axis].max(point[axis]);
                }
            }
        }
        (min, max)
    }
}

fn run_export(doc: &CadDocument, options: &GlbOptions) -> (GlbExport, Glb) {
    let export = export_document(doc, options);
    let glb = parse_glb(&export.glb);
    (export, glb)
}

fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance
}

fn assert_vec_close(actual: [f32; 3], expected: [f64; 3], tolerance: f64, what: &str) {
    for axis in 0..3 {
        assert!(
            close(actual[axis] as f64, expected[axis], tolerance),
            "{what}: {actual:?} != {expected:?}"
        );
    }
}

fn srgb_to_linear(channel: u8) -> f64 {
    let c = channel as f64 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Glb Y-up metres of the fixture's 3D extents after `$INSBASE` is removed:
/// x -100..805, y -230..380, z 0..760 mm, then (x, y, z) -> (x, z, -y).
const EXPECTED_MIN_M: [f64; 3] = [-0.100, 0.000, -0.380];
const EXPECTED_MAX_M: [f64; 3] = [0.805, 0.760, 0.230];

// ---------------------------------------------------------------- tests

#[test]
fn glb_container_has_a_json_and_a_bin_chunk() {
    let (export, glb) = run_export(&cabinet(), &GlbOptions::default());
    assert!(export.report.triangle_count > 0);
    assert_eq!(glb.json["scenes"].as_array().unwrap().len(), 1);
    assert_eq!(glb.json["scene"], 0);
    // Accessor ranges stay inside their buffer views.
    for accessor in glb.json["accessors"].as_array().unwrap() {
        let view = &glb.json["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
        let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let length = view["byteLength"].as_u64().unwrap() as usize;
        assert_eq!(offset % 4, 0, "buffer view offsets are 4-byte aligned");
        assert!(offset + length <= glb.bin.len());
    }
}

#[test]
fn box_has_twelve_welded_triangles() {
    let (_, glb) = run_export(&cabinet(), &GlbOptions::default());
    let primitive = glb.primitive_named("Carcass#FF0000");
    assert_eq!(glb.triangles_of(primitive), 12);
    assert_eq!(primitive["mode"].as_u64().unwrap_or(4), 4, "triangle list");
    // Six faces, four corners each: welded on position, normal, and UV.
    let positions = glb.accessor(primitive["attributes"]["POSITION"].as_u64().unwrap());
    assert_eq!(positions["count"], 24);
    assert_eq!(glb.triangles_named("Carcass#0A141E"), 12);
    assert_eq!(glb.triangles_named("Glass"), 12);
}

#[test]
fn polyface_mesh_is_double_sided_and_solids_are_not() {
    let (_, glb) = run_export(&cabinet(), &GlbOptions::default());
    assert_eq!(glb.triangles_named("Panel"), 12);
    let materials = glb.materials_by_name();
    assert_eq!(materials["Panel"]["doubleSided"], true);
    for name in ["Carcass#FF0000", "Handles", "Appliance", "Glass"] {
        assert_ne!(
            materials[name].get("doubleSided"),
            Some(&Value::Bool(true)),
            "{name} is an ACIS solid with reliable winding"
        );
    }
}

#[test]
fn block_insert_on_layer_zero_takes_the_insert_layer() {
    let (_, glb) = run_export(&cabinet(), &GlbOptions::default());
    assert_eq!(glb.triangles_named("Appliance"), 12);
    assert!(!glb.materials_by_name().contains_key("0"));
}

#[test]
fn cylinder_triangle_count_grows_with_a_finer_tolerance() {
    let doc = cabinet();
    let coarse = GlbOptions {
        chord_tolerance: Some(0.5),
        ..GlbOptions::default()
    };
    let fine = GlbOptions {
        chord_tolerance: Some(0.001),
        ..GlbOptions::default()
    };
    let (_, coarse) = run_export(&doc, &coarse);
    let (_, fine) = run_export(&doc, &fine);
    let coarse_count = coarse.triangles_named("Handles");
    let fine_count = fine.triangles_named("Handles");
    // Two caps and a ruled side: at least 4 triangles per circumferential segment.
    assert!(coarse_count >= 4 * 16, "coarse cylinder {coarse_count}");
    assert!(
        fine_count as f64 >= coarse_count as f64 * 1.5,
        "finer tolerance must add facets: coarse {coarse_count}, fine {fine_count}"
    );
    // Planar boxes do not change with the tolerance.
    assert_eq!(coarse.triangles_named("Carcass#FF0000"), 12);
    assert_eq!(fine.triangles_named("Carcass#FF0000"), 12);
}

#[test]
fn compile_options_chord_tolerance_reaches_the_faceter() {
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Solid3D(Box::new(solid(
        primitives::build_cylinder([0.0, 0.0, 0.0], CYLINDER_RADIUS, 100.0),
        "0",
    ))))
    .unwrap();
    let count = |tolerance: Option<f64>| {
        let options = CompileOptions {
            visual_style: VisualStyleRequest::Standard(StandardVisualStyle::GouraudShaded),
            chord_tolerance: tolerance,
            ..CompileOptions::default()
        };
        let scene = compile(&doc, &options);
        scene
            .fills
            .iter()
            .map(|fill| fill.triangles.len() / 3)
            .sum::<usize>()
    };
    let derived = count(None);
    let coarse = count(Some(0.5));
    let fine = count(Some(0.001));
    assert!(derived > 0);
    assert!(fine > coarse, "coarse {coarse}, fine {fine}");
    // The radius (10) times the derived ratio 0.002 of a ~100 diagonal is
    // about 0.2: coarser than the fine request.
    assert!(fine > derived, "derived {derived}, fine {fine}");
}

#[test]
fn bounding_box_is_in_metres_y_up_from_the_base_point() {
    let (export, glb) = run_export(&cabinet(), &GlbOptions::default());
    let (min, max) = glb.position_bounds();
    assert_vec_close(min, EXPECTED_MIN_M, 1e-4, "min");
    assert_vec_close(max, EXPECTED_MAX_M, 1e-4, "max");

    // Accessor min/max agree with the data.
    for primitive in glb.primitives() {
        let accessor = glb.accessor(primitive["attributes"]["POSITION"].as_u64().unwrap());
        assert_eq!(accessor["min"].as_array().unwrap().len(), 3);
        assert_eq!(accessor["max"].as_array().unwrap().len(), 3);
    }

    // The report keeps millimetres in the drawing's own Z-up axes.
    let (report_min, report_max) = export.report.bbox_mm.expect("bounding box");
    for (actual, expected) in report_min.iter().zip([-100.0, -230.0, 0.0]) {
        assert!(close(*actual, expected, 1e-3), "{report_min:?}");
    }
    for (actual, expected) in report_max.iter().zip([805.0, 380.0, 760.0]) {
        assert!(close(*actual, expected, 1e-3), "{report_max:?}");
    }
}

#[test]
fn unitless_drawings_are_millimetres_and_units_can_be_overridden() {
    let mut doc = cabinet();
    doc.header.insertion_units = 0;
    let (export, glb) = run_export(&doc, &GlbOptions::default());
    assert_eq!(export.report.source_unit, "millimeters");
    let (_, max) = glb.position_bounds();
    assert_vec_close(max, EXPECTED_MAX_M, 1e-4, "unitless max");

    let metres = GlbOptions {
        unit_override: Some(6),
        ..GlbOptions::default()
    };
    let (export, glb) = run_export(&doc, &metres);
    assert_eq!(export.report.source_unit, "meters");
    let (_, max) = glb.position_bounds();
    assert_vec_close(
        max,
        [805.0, 760.0, 230.0],
        1e-2,
        "drawing units read as metres",
    );

    doc.header.insertion_units = 1;
    let (export, glb) = run_export(&doc, &GlbOptions::default());
    assert_eq!(export.report.source_unit, "inches");
    let (_, max) = glb.position_bounds();
    assert_vec_close(
        max,
        [805.0 * 0.0254, 760.0 * 0.0254, 230.0 * 0.0254],
        1e-4,
        "inches",
    );
}

#[test]
fn materials_are_named_after_layers_with_their_colours() {
    let (export, glb) = run_export(&cabinet(), &GlbOptions::default());
    let materials = glb.materials_by_name();
    let mut names: Vec<&str> = materials.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "Appliance",
            "Carcass#0A141E",
            "Carcass#FF0000",
            "Glass",
            "Handles",
            "Panel"
        ],
        "one material per layer and colour; a suffix only where a layer has two colours"
    );
    assert_eq!(export.report.materials.len(), 6);
    assert_eq!(glb.primitives().len(), 6, "one primitive per material");

    let expect = |name: &str, rgb: [u8; 3], alpha: f64| {
        let pbr = &materials[name]["pbrMetallicRoughness"];
        let factor: Vec<f64> = pbr["baseColorFactor"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap())
            .collect();
        let expected = [
            srgb_to_linear(rgb[0]),
            srgb_to_linear(rgb[1]),
            srgb_to_linear(rgb[2]),
            alpha,
        ];
        for (actual, expected) in factor.iter().zip(expected) {
            assert!(
                close(*actual, expected, 2e-3),
                "{name}: {factor:?} vs {expected:?}"
            );
        }
        assert_eq!(pbr["metallicFactor"].as_f64(), Some(0.0), "{name} metallic");
        assert_eq!(
            pbr["roughnessFactor"].as_f64(),
            Some(0.5),
            "{name} roughness"
        );
    };
    expect("Carcass#FF0000", [255, 0, 0], 1.0);
    expect("Carcass#0A141E", [10, 20, 30], 1.0);
    expect("Handles", [200, 180, 40], 1.0);
    expect("Panel", [0, 255, 0], 1.0);
    expect("Appliance", [0, 0, 255], 1.0);
    expect("Glass", [0, 255, 255], 0.5);

    assert_eq!(materials["Glass"]["alphaMode"], "BLEND");
    for name in ["Carcass#FF0000", "Handles", "Panel", "Appliance"] {
        let mode = materials[name].get("alphaMode").and_then(Value::as_str);
        assert!(
            mode.is_none() || mode == Some("OPAQUE"),
            "{name} is opaque: {mode:?}"
        );
    }
}

#[test]
fn hatches_text_and_lines_do_not_reach_the_glb() {
    let (export, glb) = run_export(&cabinet(), &GlbOptions::default());
    assert!(!glb
        .materials_by_name()
        .keys()
        .any(|name| name.starts_with("Annotation")));
    assert!(export
        .report
        .materials
        .iter()
        .all(|material| material.layer != "Annotation"));
    // Everything but the cylinder is a 12-triangle box.
    let cylinder = glb.triangles_named("Handles");
    assert_eq!(glb.total_triangles(), 12 * 5 + cylinder);
    assert_eq!(export.report.triangle_count, glb.total_triangles());
    // The far-away hatch, text, and line would blow up the extents.
    let (min, max) = glb.position_bounds();
    assert_vec_close(min, EXPECTED_MIN_M, 1e-4, "min");
    assert_vec_close(max, EXPECTED_MAX_M, 1e-4, "max");
}

#[test]
fn normals_are_unit_length_and_follow_the_winding() {
    let (_, glb) = run_export(&cabinet(), &GlbOptions::default());
    for primitive in glb.primitives() {
        let attributes = &primitive["attributes"];
        let positions = glb.floats(attributes["POSITION"].as_u64().unwrap(), 3);
        let normals = glb.floats(attributes["NORMAL"].as_u64().unwrap(), 3);
        let uvs = glb.floats(attributes["TEXCOORD_0"].as_u64().unwrap(), 2);
        assert_eq!(positions.len(), normals.len());
        assert_eq!(positions.len(), uvs.len(), "one UV per vertex");
        for normal in &normals {
            let length =
                (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            assert!((length - 1.0).abs() < 1e-4, "normal length {length}");
        }
        let double_sided = glb.material(primitive)["doubleSided"] == true;
        if double_sided {
            continue;
        }
        let indices = glb.indices(primitive["indices"].as_u64().unwrap());
        for triangle in indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|corner| {
                let p = &positions[triangle[corner] as usize];
                [p[0] as f64, p[1] as f64, p[2] as f64]
            });
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let geometric = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            let n: Vec<f64> = triangle
                .iter()
                .map(|index| &normals[*index as usize])
                .fold([0.0f64; 3], |sum, normal| {
                    [
                        sum[0] + normal[0] as f64,
                        sum[1] + normal[1] as f64,
                        sum[2] + normal[2] as f64,
                    ]
                })
                .to_vec();
            let dot = geometric[0] * n[0] + geometric[1] * n[1] + geometric[2] * n[2];
            assert!(
                dot > 0.0,
                "winding and normals disagree in {}",
                glb.material(primitive)["name"]
            );
        }
    }
}

#[test]
fn top_face_points_up_in_gltf() {
    let (_, glb) = run_export(&cabinet(), &GlbOptions::default());
    let primitive = glb.primitive_named("Carcass#0A141E");
    let positions = glb.floats(primitive["attributes"]["POSITION"].as_u64().unwrap(), 3);
    let normals = glb.floats(primitive["attributes"]["NORMAL"].as_u64().unwrap(), 3);
    // Worktop top surface: z = 760 mm, glTF y = 0.76 m.
    let up = positions
        .iter()
        .zip(&normals)
        .filter(|(point, _)| (point[1] - 0.76).abs() < 1e-4)
        .filter(|(_, normal)| normal[1] > 0.9)
        .count();
    assert_eq!(up, 4, "four top corners with a +Y normal");
}

#[test]
fn uvs_are_box_projected_in_metres() {
    let (_, glb) = run_export(&cabinet(), &GlbOptions::default());
    let primitive = glb.primitive_named("Carcass#FF0000");
    let uvs = glb.floats(primitive["attributes"]["TEXCOORD_0"].as_u64().unwrap(), 2);
    let normals = glb.floats(primitive["attributes"]["NORMAL"].as_u64().unwrap(), 3);
    for uv in &uvs {
        assert!(uv[0].is_finite() && uv[1].is_finite());
    }
    // UVs come from world position, so compare spans face by face. The box is
    // 600 x 560 x 720 mm: glTF X 0.60 m, Y (drawing Z) 0.72 m, Z 0.56 m.
    let mut faces: HashMap<[i32; 3], Vec<[f32; 2]>> = HashMap::new();
    for (uv, normal) in uvs.iter().zip(&normals) {
        let key = [0, 1, 2].map(|axis| normal[axis].round() as i32);
        faces.entry(key).or_default().push([uv[0], uv[1]]);
    }
    assert_eq!(faces.len(), 6, "six flat faces");
    let span = |values: &[[f32; 2]], lane: usize| {
        let lane = values.iter().map(|uv| uv[lane] as f64);
        lane.clone().fold(f64::NEG_INFINITY, f64::max) - lane.fold(f64::INFINITY, f64::min)
    };
    #[expect(clippy::iter_over_hash_type, reason = "each entry is checked on its own")]
    for (normal, values) in &faces {
        let mut spans = [span(values, 0), span(values, 1)];
        spans.sort_by(f64::total_cmp);
        let expected = match normal {
            [_, 0, 0] => [0.56, 0.72],
            [0, _, 0] => [0.56, 0.60],
            _ => [0.60, 0.72],
        };
        assert!(
            close(spans[0], expected[0], 1e-4) && close(spans[1], expected[1], 1e-4),
            "face {normal:?}: UV spans {spans:?}, expected {expected:?} (1 UV = 1 m)"
        );
    }
}

#[test]
fn root_node_extras_describe_the_source() {
    let (export, glb) = run_export(&cabinet(), &GlbOptions::default());
    let scene = &glb.json["scenes"][0];
    let roots = scene["nodes"].as_array().unwrap();
    assert_eq!(roots.len(), 1, "one root node");
    let root = &glb.json["nodes"][roots[0].as_u64().unwrap() as usize];
    let extras = &root["extras"];
    assert_eq!(extras["source_unit"], "millimeters");
    assert_eq!(
        extras["triangle_count"].as_u64().unwrap() as usize,
        export.report.triangle_count
    );
    let min: Vec<f64> = extras["bbox_mm"]["min"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_f64().unwrap())
        .collect();
    let max: Vec<f64> = extras["bbox_mm"]["max"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_f64().unwrap())
        .collect();
    assert!(close(min[0], -100.0, 1e-3) && close(min[1], -230.0, 1e-3) && close(min[2], 0.0, 1e-3));
    assert!(close(max[0], 805.0, 1e-3) && close(max[1], 380.0, 1e-3) && close(max[2], 760.0, 1e-3));
}

#[test]
fn glb_reloads_through_the_crate_importer() {
    let (export, glb) = run_export(&cabinet(), &GlbOptions::default());
    let imported = GltfImporter::from_bytes(export.glb.clone())
        .import()
        .expect("the crate's own glTF importer reads the GLB");
    let mut faces = 0;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut meshes = 0;
    for entity in imported.entities() {
        if let EntityType::Mesh(mesh) = entity {
            meshes += 1;
            faces += mesh.faces.len();
            for vertex in &mesh.vertices {
                for (axis, value) in [vertex.x, vertex.y, vertex.z].into_iter().enumerate() {
                    min[axis] = min[axis].min(value);
                    max[axis] = max[axis].max(value);
                }
            }
        }
    }
    assert_eq!(meshes, glb.primitives().len(), "one mesh per primitive");
    assert_eq!(faces, export.report.triangle_count);
    for axis in 0..3 {
        assert!(close(min[axis], EXPECTED_MIN_M[axis], 1e-4), "min {min:?}");
        assert!(close(max[axis], EXPECTED_MAX_M[axis], 1e-4), "max {max:?}");
    }
}

#[test]
fn scene_entry_point_writes_the_same_geometry() {
    let doc = cabinet();
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(StandardVisualStyle::GouraudShaded),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    let scene_options = SceneGlbOptions {
        metres_per_unit: 0.001,
        source_unit: "millimeters".to_string(),
        base_point: Vector3::new(100.0, 200.0, 0.0),
        ..SceneGlbOptions::default()
    };
    let from_scene = scene_to_glb(&scene, &scene_options);
    let glb = parse_glb(&from_scene.glb);
    let from_document = export_document(&doc, &GlbOptions::default());
    assert_eq!(
        from_scene.report.triangle_count,
        from_document.report.triangle_count
    );
    let (min, max) = glb.position_bounds();
    assert_vec_close(min, EXPECTED_MIN_M, 1e-4, "min");
    assert_vec_close(max, EXPECTED_MAX_M, 1e-4, "max");
}

#[test]
fn drawing_without_3d_content_yields_no_triangles() {
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 10.0, 10.0, 0.0,
    )))
    .unwrap();
    let (export, glb) = run_export(&doc, &GlbOptions::default());
    assert_eq!(export.report.triangle_count, 0);
    assert!(export.report.bbox_mm.is_none());
    assert!(glb
        .json
        .get("meshes")
        .and_then(Value::as_array)
        .is_none_or(|meshes| meshes.is_empty()));
}

/// The converter reads files, so the fixture must survive the crate's own
/// DWG and DXF writers. This also leaves the fixture in the test tmp dir for
/// a manual `cargo run --example dwg2glb`.
#[test]
fn fixture_survives_dwg_and_dxf_round_trips() {
    let doc = cabinet();
    let expected = export_document(&doc, &GlbOptions::default()).report;

    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("export_glb");
    std::fs::create_dir_all(&dir).unwrap();

    let dwg_path = dir.join("cabinet.dwg");
    acadrust::DwgWriter::write_to_file(&dwg_path, &doc).unwrap();
    let dwg = acadrust::DwgReader::from_file(&dwg_path)
        .unwrap()
        .read()
        .unwrap();

    let dxf_path = dir.join("cabinet.dxf");
    acadrust::DxfWriter::new(&doc)
        .write_to_file(&dxf_path)
        .unwrap();
    let dxf = acadrust::DxfReader::from_file(&dxf_path)
        .unwrap()
        .read()
        .unwrap();

    for (label, reread) in [("DWG", dwg), ("DXF", dxf)] {
        let report = export_document(&reread, &GlbOptions::default()).report;
        assert_eq!(report.triangle_count, expected.triangle_count, "{label}");
        assert_eq!(report.source_unit, "millimeters", "{label}");
        let names = |report: &acadrust::io::export::gltf::ExportReport| {
            let mut names: Vec<String> = report
                .materials
                .iter()
                .map(|material| material.name.clone())
                .collect();
            names.sort();
            names
        };
        assert_eq!(names(&report), names(&expected), "{label}");
        let (min, max) = report.bbox_mm.unwrap();
        let (expected_min, expected_max) = expected.bbox_mm.unwrap();
        for axis in 0..3 {
            assert!(
                close(min[axis], expected_min[axis], 1e-3),
                "{label} {min:?}"
            );
            assert!(
                close(max[axis], expected_max[axis], 1e-3),
                "{label} {max:?}"
            );
        }
    }
}

#[test]
fn report_json_lists_skipped_and_fallback_entities() {
    use acadrust::render::{EntityRef, FallbackEntry, ResolvedVisualStyle, Scene, SkippedEntity};
    use acadrust::types::Handle;

    let source = |value: u64| EntityRef {
        handle: Handle::new(value),
        insert_path: vec![Handle::new(0x2A)].into(),
    };
    let scene = Scene {
        strokes: Vec::new(),
        fills: Vec::new(),
        glyphs: Vec::new(),
        pictures: Vec::new(),
        fallbacks: vec![FallbackEntry {
            kind: "ProxyEntity".to_string(),
            source: source(0x1F),
        }],
        skipped: vec![SkippedEntity {
            kind: "Solid3D".to_string(),
            reason: "ACIS data could not be parsed".to_string(),
            source: source(0x20),
        }],
        fonts: Vec::new(),
        missing_fonts: Vec::new(),
        font_substitutions: Vec::new(),
        dash_vertices: 0,
        patterns: Vec::new(),
        paper: None,
        visual_style: ResolvedVisualStyle::from_standard(StandardVisualStyle::GouraudShaded),
        model_lineweight_px_per_mm: 8.0,
        sheet_units_per_mm: 0.0,
    };
    let export = scene_to_glb(&scene, &SceneGlbOptions::default());
    assert_eq!(export.report.triangle_count, 0);
    let report: Value = serde_json::from_str(&export.report.to_json()).unwrap();
    assert_eq!(report["skipped"][0]["kind"], "Solid3D");
    assert_eq!(
        report["skipped"][0]["reason"],
        "ACIS data could not be parsed"
    );
    assert_eq!(report["skipped"][0]["source"]["handle"], "20");
    assert_eq!(report["skipped"][0]["source"]["insert_path"][0], "2A");
    assert_eq!(report["fallbacks"][0]["kind"], "ProxyEntity");
    assert!(report["fallbacks"][0]["reason"].as_str().is_some());
    assert_eq!(report["fallbacks"][0]["source"]["handle"], "1F");
}

/// Sub-micron triangles have a cross product below any fixed absolute
/// threshold once converted to metres, but they are still real triangles.
/// Real connector drawings contain such facets; they must not panic.
#[test]
fn tiny_triangles_are_written_without_panicking() {
    use acadrust::render::{
        DrawPath, EntityRef, Fill, LightingModel, ResolvedVisualStyle, Scene, Style,
    };
    use acadrust::types::Handle;

    // 0.0005 mm legs: in metres the doubled area is 2.5e-13.
    let leg = 0.0005;
    let fill = Fill {
        triangles: vec![
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(leg, 0.0, 0.0),
            Vector3::new(0.0, leg, 0.0),
        ],
        style: Style {
            layer: "Tiny".to_string(),
            aci7: false,
            rgb: [200, 200, 200],
            opacity: 1.0,
            lineweight_mm: 0.0,
            cosmetic: true,
            sheet: false,
        }.into(),
        source: EntityRef {
            handle: Handle::new(0x40),
            insert_path: Vec::new().into(),
        },
        path: DrawPath::Dedicated,
        background: false,
        vertex_rgb: Vec::new(),
        normals: vec![Vector3::new(0.0, 0.0, 1.0); 3],
        lighting: LightingModel::Phong,
        analytic: None,
        order: 0,
    };
    let scene = Scene {
        strokes: Vec::new(),
        fills: vec![fill],
        glyphs: Vec::new(),
        pictures: Vec::new(),
        fallbacks: Vec::new(),
        skipped: Vec::new(),
        fonts: Vec::new(),
        missing_fonts: Vec::new(),
        font_substitutions: Vec::new(),
        dash_vertices: 0,
        patterns: Vec::new(),
        paper: None,
        visual_style: ResolvedVisualStyle::from_standard(StandardVisualStyle::GouraudShaded),
        model_lineweight_px_per_mm: 8.0,
        sheet_units_per_mm: 0.0,
    };
    let export = scene_to_glb(&scene, &SceneGlbOptions::default());
    assert_eq!(export.report.triangle_count, 1);
    assert_eq!(export.report.degenerate_triangles, 0);
    let glb = parse_glb(&export.glb);
    let primitive = glb.primitive_named("Tiny");
    let normals = glb.floats(primitive["attributes"]["NORMAL"].as_u64().unwrap(), 3);
    // Drawing +Z is glTF +Y.
    assert!(normals.iter().all(|normal| normal[1] > 0.99), "{normals:?}");
}

// ---------------------------------------------------------------- gap repair

/// One solid's fill, as the scene compiler would emit it.
fn solid_fill(triangles: Vec<Vector3>) -> acadrust::render::Fill {
    use acadrust::render::{DrawPath, EntityRef, Fill, LightingModel, Style};
    let normals = triangles
        .as_chunks::<3>().0.iter()
        .flat_map(|t| {
            let n = (t[1] - t[0]).cross(&(t[2] - t[0])).normalize();
            [n, n, n]
        })
        .collect();
    Fill {
        triangles,
        style: Style {
            layer: "Part".to_string(),
            aci7: false,
            rgb: [180, 180, 180],
            opacity: 1.0,
            lineweight_mm: 0.0,
            cosmetic: true,
            sheet: false,
        }.into(),
        source: EntityRef {
            handle: acadrust::types::Handle::new(0x50),
            insert_path: Vec::new().into(),
        },
        path: DrawPath::Dedicated,
        background: false,
        vertex_rgb: Vec::new(),
        normals,
        lighting: LightingModel::Phong,
        analytic: None,
        order: 0,
    }
}

fn scene_of(fills: Vec<acadrust::render::Fill>) -> acadrust::render::Scene {
    use acadrust::render::{ResolvedVisualStyle, Scene};
    Scene {
        strokes: Vec::new(),
        fills,
        glyphs: Vec::new(),
        pictures: Vec::new(),
        fallbacks: Vec::new(),
        skipped: Vec::new(),
        fonts: Vec::new(),
        missing_fonts: Vec::new(),
        font_substitutions: Vec::new(),
        dash_vertices: 0,
        patterns: Vec::new(),
        paper: None,
        visual_style: ResolvedVisualStyle::from_standard(StandardVisualStyle::GouraudShaded),
        model_lineweight_px_per_mm: 8.0,
        sheet_units_per_mm: 0.0,
    }
}

/// Fan of a convex polygon (counter-clockwise seen from outside) from its
/// first point.
fn fan(polygon: &[Vector3]) -> Vec<Vector3> {
    (1..polygon.len() - 1)
        .flat_map(|i| [polygon[0], polygon[i], polygon[i + 1]])
        .collect()
}

/// `count` + 1 points from `a` to `b`.
fn run(a: Vector3, b: Vector3, count: usize) -> Vec<Vector3> {
    (0..=count)
        .map(|i| a + (b - a) * (i as f64 / count as f64))
        .collect()
}

/// A 10 mm box whose four walls and floor form one shell and whose lid is a
/// separate face `lift` above the walls' top edges. The walls sample each
/// top edge with 4 segments and the lid with 3, as two unsewn ACIS faces
/// would, so the seam has misaligned points as well as a gap.
fn box_with_loose_lid(lift: f64) -> Vec<Vector3> {
    let p = |x: f64, y: f64, z: f64| Vector3::new(x, y, z);
    let corners = [
        p(0.0, 0.0, 0.0),
        p(10.0, 0.0, 0.0),
        p(10.0, 10.0, 0.0),
        p(0.0, 10.0, 0.0),
    ];
    let mut triangles = fan(&[corners[0], corners[3], corners[2], corners[1]]);
    for side in 0..4 {
        let (a, b) = (corners[side], corners[(side + 1) % 4]);
        let top = |q: Vector3| p(q.x, q.y, 10.0);
        // Seen from outside: a, b, then the top edge from b back to a.
        let mut wall = vec![a, b];
        wall.extend(run(top(b), top(a), 4));
        triangles.extend(fan(&wall));
    }
    let lid_z = 10.0 + lift;
    let lid_corners = corners.map(|c| p(c.x, c.y, lid_z));
    let mut lid = vec![p(5.0, 5.0, lid_z)];
    for side in 0..4 {
        let points = run(lid_corners[side], lid_corners[(side + 1) % 4], 3);
        lid.extend(&points[..3]);
    }
    lid.push(lid[1]);
    triangles.extend(fan(&lid));
    triangles
}

/// Open edges of the written GLB, welding vertices by exact position.
fn glb_open_edges(glb: &Glb) -> usize {
    let mut open = 0;
    for primitive in glb.primitives() {
        let positions = glb.floats(primitive["attributes"]["POSITION"].as_u64().unwrap(), 3);
        let indices = glb.indices(primitive["indices"].as_u64().unwrap());
        let key = |i: u32| {
            positions[i as usize]
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>()
        };
        let mut count: HashMap<(Vec<u32>, Vec<u32>), usize> = HashMap::new();
        for t in indices.as_chunks::<3>().0 {
            for k in 0..3 {
                let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
                let edge = if a < b { (a, b) } else { (b, a) };
                *count.entry(edge).or_default() += 1;
            }
        }
        open += count.values().filter(|&&c| c == 1).count();
    }
    open
}

/// Total triangle area of the written GLB, in square metres.
fn glb_area(glb: &Glb) -> f64 {
    let mut area = 0.0;
    for primitive in glb.primitives() {
        let positions = glb.floats(primitive["attributes"]["POSITION"].as_u64().unwrap(), 3);
        let indices = glb.indices(primitive["indices"].as_u64().unwrap());
        for t in indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|k| {
                let v = &positions[t[k] as usize];
                [v[0] as f64, v[1] as f64, v[2] as f64]
            });
            let (u, v) = (
                [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            area += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0;
        }
    }
    area
}

/// Whether a drawing point (mm, Z-up) lies on one of the GLB's triangles.
fn covered(glb: &Glb, point: [f64; 3]) -> bool {
    let p = [point[0] / 1000.0, point[2] / 1000.0, -point[1] / 1000.0];
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    for primitive in glb.primitives() {
        let positions = glb.floats(primitive["attributes"]["POSITION"].as_u64().unwrap(), 3);
        let indices = glb.indices(primitive["indices"].as_u64().unwrap());
        for t in indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|k| {
                let v = &positions[t[k] as usize];
                [v[0] as f64, v[1] as f64, v[2] as f64]
            });
            let n = cross(sub(b, a), sub(c, a));
            let area2 = dot(n, n);
            if area2 <= 0.0 || dot(n, sub(p, a)).abs() / area2.sqrt() > 1e-8 {
                continue;
            }
            let inside = [(a, b), (b, c), (c, a)]
                .iter()
                .all(|&(u, v)| dot(cross(sub(v, u), sub(p, u)), n) >= -1e-12 * area2);
            if inside {
                return true;
            }
        }
    }
    false
}

/// Unsewn faces leave hairline cracks with misaligned samples (the Alexis
/// handles: 60 of 106 edges in one solid have a single face, and the gap at
/// the inner turn reaches 1.15 mm). With `close_gaps` the writer covers such
/// seams: every point of the crack lies on a triangle, and no open edge of
/// the solid is left uncovered.
///
/// (The red version of this test asked for a topologically closed result
/// via stitched points. On real seams, where several open chains meet,
/// stitching left more open edges than it closed, so the repair bridges
/// cracks instead and the test checks coverage.)
#[test]
fn close_gaps_covers_a_seam_between_unsewn_faces() {
    let scene = scene_of(vec![solid_fill(box_with_loose_lid(0.01))]);
    let plain = scene_to_glb(&scene, &SceneGlbOptions::default());
    let plain_glb = parse_glb(&plain.glb);
    assert!(glb_open_edges(&plain_glb) > 0, "the fixture has a seam");
    let crack = |x: f64| [x, 0.0, 10.005];
    assert!(
        !covered(&plain_glb, crack(3.0)),
        "the fixture's crack is open"
    );

    let repaired = scene_to_glb(
        &scene,
        &SceneGlbOptions {
            close_gaps: Some(0.05),
            ..SceneGlbOptions::default()
        },
    );
    let glb = parse_glb(&repaired.glb);
    for step in 1..100 {
        let x = step as f64 * 0.1;
        assert!(covered(&glb, crack(x)), "crack open at x = {x}");
        assert!(covered(&glb, [10.0, x, 10.005]), "crack open at y = {x}");
    }
    let report = repaired
        .report
        .gap_repair
        .as_ref()
        .expect("gap repair report");
    assert!(report.open_edges_before > 0);
    assert_eq!(report.open_edges_after, 0);
    assert!(report.edges_bridged > 0);
    // The crack is covered once: the added area is the band between the
    // walls and the lid (4 sides x 10 mm x 0.01 mm), not twice that.
    let added = glb_area(&glb) - glb_area(&plain_glb);
    let band = 4.0 * 0.010 * 0.000_01;
    assert!(
        (added - band).abs() < band * 0.05,
        "added {added} m2 for a {band} m2 crack"
    );
    // The repair does not move the box: same extents within the gap.
    let (min, max) = glb.position_bounds();
    assert_vec_close(min, [0.0, 0.0, -0.010], 1e-6, "min");
    assert_vec_close(max, [0.010, 0.01001, 0.0], 1e-6, "max");
}

/// A gap wider than the limit is a real opening and stays open.
#[test]
fn close_gaps_leaves_wider_openings_alone() {
    let scene = scene_of(vec![solid_fill(box_with_loose_lid(1.0))]);
    let plain = scene_to_glb(&scene, &SceneGlbOptions::default());
    let repaired = scene_to_glb(
        &scene,
        &SceneGlbOptions {
            close_gaps: Some(0.05),
            ..SceneGlbOptions::default()
        },
    );
    assert_eq!(repaired.report.triangle_count, plain.report.triangle_count);
    assert_eq!(
        glb_open_edges(&parse_glb(&repaired.glb)),
        glb_open_edges(&parse_glb(&plain.glb))
    );
}

/// The outline of a small face is a loop of open edges too, but it is not a
/// hole: filling it would lay the face's own back over it (the screws and
/// rails, whose faces are unsewn and smaller than the limit).
#[test]
fn close_gaps_leaves_a_small_face_alone() {
    let p = |x: f64, y: f64| Vector3::new(x, y, 0.0);
    let face = fan(&[p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)]);
    let scene = scene_of(vec![solid_fill(face)]);
    let repaired = scene_to_glb(
        &scene,
        &SceneGlbOptions {
            close_gaps: Some(2.0),
            ..SceneGlbOptions::default()
        },
    );
    assert_eq!(repaired.report.triangle_count, 2);
    let report = repaired.report.gap_repair.as_ref().unwrap();
    assert_eq!(report.holes_filled, 0);
    assert_eq!(report.open_edges_after, 4);
}

/// Fine detail such as a thread puts thousands of open edges within one
/// limit of each other. The repair must not compare every open edge with
/// every other one.
#[test]
fn close_gaps_stays_fast_on_many_unsewn_faces() {
    // 80 x 80 separate 0.1 mm squares, each shrunk by 1 micron so no two
    // share a point: 25,600 open edges, every one next to a crack.
    let mut triangles = Vec::new();
    for i in 0..80 {
        for j in 0..80 {
            let (x, y) = (i as f64 * 0.1, j as f64 * 0.1);
            let p = |dx: f64, dy: f64| Vector3::new(x + dx, y + dy, 0.0);
            triangles.extend(fan(&[
                p(0.001, 0.001),
                p(0.099, 0.001),
                p(0.099, 0.099),
                p(0.001, 0.099),
            ]));
        }
    }
    let scene = scene_of(vec![solid_fill(triangles)]);
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let repaired = scene_to_glb(
            &scene,
            &SceneGlbOptions {
                close_gaps: Some(2.0),
                ..SceneGlbOptions::default()
            },
        );
        done.send(repaired.report.gap_repair.unwrap()).unwrap();
    });
    let report = wait
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("gap repair took longer than 30 s");
    assert_eq!(report.open_edges_before, 4 * 80 * 80);
    assert_eq!(report.holes_filled, 0);
    assert!(report.edges_bridged > 0);
}

/// A small hole with nothing on the other side (the ends of the Alexis
/// crescent) is filled when every new edge fits within the limit.
#[test]
fn close_gaps_fills_a_small_hole() {
    let p = |x: f64, y: f64| Vector3::new(x, y, 0.0);
    // A 10 x 10 plate with a 0.5 x 0.5 hole: four trapezoids around it.
    let outer = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
    let inner = [p(4.75, 4.75), p(5.25, 4.75), p(5.25, 5.25), p(4.75, 5.25)];
    let mut triangles = Vec::new();
    for side in 0..4 {
        let next = (side + 1) % 4;
        triangles.extend(fan(&[outer[side], outer[next], inner[next], inner[side]]));
    }
    let scene = scene_of(vec![solid_fill(triangles)]);
    let small = scene_to_glb(
        &scene,
        &SceneGlbOptions {
            close_gaps: Some(1.0),
            ..SceneGlbOptions::default()
        },
    );
    // Only the plate's outer rim is left open.
    assert_eq!(glb_open_edges(&parse_glb(&small.glb)), 4);
    assert_eq!(small.report.gap_repair.as_ref().unwrap().holes_filled, 1);
    let too_small = scene_to_glb(
        &scene,
        &SceneGlbOptions {
            close_gaps: Some(0.25),
            ..SceneGlbOptions::default()
        },
    );
    assert_eq!(glb_open_edges(&parse_glb(&too_small.glb)), 8);
}

// ---------------------------------------------------------------- assemblies

/// Triangles of one mesh of an assembled GLB.
fn mesh_triangles(glb: &Glb, mesh: usize) -> usize {
    glb.json["meshes"][mesh]["primitives"]
        .as_array()
        .unwrap()
        .iter()
        .map(|primitive| glb.triangles_of(primitive))
        .sum()
}

fn node_named<'a>(glb: &'a Glb, name: &str) -> (usize, &'a Value) {
    glb.json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .find(|(_, node)| node["name"] == name)
        .unwrap_or_else(|| panic!("no node named {name}"))
}

/// Hardware parts are drawn as several solids in one drawing (a drawer
/// runner's cabinet, middle and drawer members), and an animation needs them
/// apart. Each top-level entity that has faces gets its own GLB, and
/// together they hold exactly what the whole drawing exports.
#[test]
fn export_by_entity_writes_one_glb_per_top_level_entity() {
    let doc = cabinet();
    let whole = export_document(&doc, &GlbOptions::default());
    let parts = export_document_by_entity(&doc, &GlbOptions::default());
    // Carcass, top, handle, panel, appliance insert, glass.
    assert_eq!(parts.len(), 6);
    let mut handles: Vec<u64> = parts.iter().map(|(handle, _)| handle.value()).collect();
    handles.sort_unstable();
    handles.dedup();
    assert_eq!(handles.len(), 6, "one GLB per entity");
    let mut total = 0;
    for (handle, part) in &parts {
        let glb = parse_glb(&part.glb);
        assert!(glb.total_triangles() > 0, "entity {handle:?} has faces");
        assert_eq!(glb.total_triangles(), part.report.triangle_count);
        total += part.report.triangle_count;
    }
    assert_eq!(total, whole.report.triangle_count);
    // Every part keeps the drawing's frame: same base point and units.
    for (_, part) in &parts {
        assert_eq!(part.report.base_point, whole.report.base_point);
        assert_eq!(part.report.metres_per_unit, 0.001);
    }
}

/// An assembly is one GLB with a node per group and part: a door or drawer
/// node moves its parts together. Parts keep their meshes and their source
/// description; identical materials are written once.
#[test]
fn assembly_nests_parts_under_named_nodes() {
    let doc = cabinet();
    let parts = export_document_by_entity(&doc, &GlbOptions::default());
    let carcass = &parts[0].1;
    let top = &parts[1].1;
    let root = AssemblyNode {
        name: "cabinet".to_string(),
        children: vec![
            AssemblyNode {
                name: "carcass".to_string(),
                children: vec![AssemblyNode {
                    name: "body".to_string(),
                    glb: Some(carcass.glb.clone()),
                    ..AssemblyNode::default()
                }],
                ..AssemblyNode::default()
            },
            AssemblyNode {
                name: "door".to_string(),
                translation: gltf_translation(Vector3::new(100.0, 20.0, 30.0), 0.001),
                children: vec![AssemblyNode {
                    name: "top".to_string(),
                    glb: Some(top.glb.clone()),
                    extras: Some(serde_json::json!({ "followDoor": true })),
                    ..AssemblyNode::default()
                }],
                ..AssemblyNode::default()
            },
        ],
        ..AssemblyNode::default()
    };
    let glb = parse_glb(&assemble_glb(&root).expect("assembles"));

    let (root_index, root_node) = node_named(&glb, "cabinet");
    assert_eq!(
        glb.json["scenes"][0]["nodes"],
        serde_json::json!([root_index])
    );
    let child_names: Vec<&str> = root_node["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|index| {
            glb.json["nodes"][index.as_u64().unwrap() as usize]["name"]
                .as_str()
                .unwrap()
        })
        .collect();
    assert_eq!(child_names, ["carcass", "door"]);

    // Drawing (100, 20, 30) mm is glTF (0.1, 0.03, -0.02) m.
    let (_, door) = node_named(&glb, "door");
    let translation: Vec<f64> = door["translation"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    for (got, want) in translation.iter().zip([0.1, 0.03, -0.02]) {
        assert!((got - want).abs() < 1e-12, "{translation:?}");
    }
    assert!(door.get("mesh").is_none(), "groups have no mesh");

    let (_, body) = node_named(&glb, "body");
    let (_, top_node) = node_named(&glb, "top");
    assert_eq!(
        mesh_triangles(&glb, body["mesh"].as_u64().unwrap() as usize),
        carcass.report.triangle_count
    );
    assert_eq!(
        mesh_triangles(&glb, top_node["mesh"].as_u64().unwrap() as usize),
        top.report.triangle_count
    );
    assert_eq!(glb.json["meshes"].as_array().unwrap().len(), 2);
    assert_eq!(top_node["extras"]["followDoor"], true);
    assert_eq!(top_node["extras"]["source"]["metres_per_unit"], 0.001);

    // Carcass and top are both on layer Carcass but differ in colour, so two
    // materials; assembling the same part twice adds none.
    assert_eq!(glb.json["materials"].as_array().unwrap().len(), 2);
    let twice = AssemblyNode {
        name: "pair".to_string(),
        children: vec![
            AssemblyNode {
                name: "a".to_string(),
                glb: Some(carcass.glb.clone()),
                ..AssemblyNode::default()
            },
            AssemblyNode {
                name: "b".to_string(),
                glb: Some(carcass.glb.clone()),
                ..AssemblyNode::default()
            },
        ],
        ..AssemblyNode::default()
    };
    let pair = parse_glb(&assemble_glb(&twice).unwrap());
    assert_eq!(pair.json["materials"].as_array().unwrap().len(), 1);
    assert_eq!(pair.json["meshes"].as_array().unwrap().len(), 2);
}

/// Bytes that are not a GLB written by this module are an error, not a
/// panic or a broken file.
#[test]
fn assembly_rejects_a_part_that_is_not_a_glb() {
    let root = AssemblyNode {
        name: "broken".to_string(),
        glb: Some(b"not a glb".to_vec()),
        ..AssemblyNode::default()
    };
    assemble_glb(&root).unwrap_err();
}

// ------------------------------------------------- material names from XDATA

/// An XDATA record for `app`, the way a CAD application tags a material.
fn tag(common: &mut acadrust::entities::EntityCommon, app: &str, values: Vec<XDataValue>) {
    let mut record = ExtendedDataRecord::new(app);
    for value in values {
        record.add_value(value);
    }
    common.extended_data.add_record(record);
}

fn named(common: &mut acadrust::entities::EntityCommon, app: &str, name: &str) {
    tag(common, app, vec![XDataValue::String(name.to_string())]);
}

fn add_block(doc: &mut CadDocument, name: &str) -> acadrust::types::Handle {
    let mut record = BlockRecord::new(name);
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    block
}

/// A 100 mm box (12 triangles) with its low corner at `x`.
fn cube(x: f64, layer: &str) -> Solid3D {
    solid(
        primitives::build_box([x + 50.0, 50.0, 50.0], 100.0, 100.0, 100.0),
        layer,
    )
}

/// Millimetre drawing of tagged parts.
///
/// | Part | Layer (colour) | XDATA | Expected material |
/// |------|----------------|-------|-------------------|
/// | box at x 0 | Steel (ACI 1) | MAT_NAME "inox2" | inox2 |
/// | box at x 200 | Steel (ACI 1) | MAT_NAME "Steel Glossy" | Steel Glossy |
/// | box at x 400 | Steel (ACI 1) | none | Steel (untagged) |
/// | box at x 600 | Trim (ACI 3) | MAT_NAME "inox2" | inox2 (merged) |
/// | insert of BLACK at x 800, block box untagged | Steel | insert: "Gloss_black" | Gloss_black |
/// | insert of OWN at x 1000, block box "Plain_white" | Steel | insert: "ignored" | Plain_white |
/// | box at x 1200 | Steel | OTHER_APP: int, then "Bej Kahve" | Bej Kahve (second app) |
/// | box at x 1400 | Steel | MAT_NAME "  " (blank), OTHER_APP "Siyah (renkler)" | Siyah (category dropped) |
fn tagged_parts() -> CadDocument {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    add_layer(&mut doc, "Steel", Color::Index(1));
    add_layer(&mut doc, "Trim", Color::Index(3));

    let mut a = cube(0.0, "Steel");
    named(&mut a.common, "MAT_NAME", "inox2");
    doc.add_entity(EntityType::Solid3D(Box::new(a))).unwrap();
    let mut b = cube(200.0, "Steel");
    named(&mut b.common, "MAT_NAME", "Steel Glossy");
    doc.add_entity(EntityType::Solid3D(Box::new(b))).unwrap();
    doc.add_entity(EntityType::Solid3D(Box::new(cube(400.0, "Steel"))))
        .unwrap();
    let mut d = cube(600.0, "Trim");
    named(&mut d.common, "MAT_NAME", "inox2");
    doc.add_entity(EntityType::Solid3D(Box::new(d))).unwrap();

    let black = add_block(&mut doc, "BLACK");
    let mut inner = cube(0.0, "0");
    inner.common.owner_handle = black;
    doc.add_entity(EntityType::Solid3D(Box::new(inner))).unwrap();
    let mut insert = Insert::new("BLACK", Vector3::new(800.0, 0.0, 0.0));
    insert.common.layer = "Steel".to_string();
    named(&mut insert.common, "MAT_NAME", "Gloss_black");
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();

    let own = add_block(&mut doc, "OWN");
    let mut inner = cube(0.0, "0");
    inner.common.owner_handle = own;
    named(&mut inner.common, "MAT_NAME", "Plain_white");
    doc.add_entity(EntityType::Solid3D(Box::new(inner))).unwrap();
    let mut insert = Insert::new("OWN", Vector3::new(1000.0, 0.0, 0.0));
    insert.common.layer = "Steel".to_string();
    named(&mut insert.common, "MAT_NAME", "ignored");
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();

    let mut g = cube(1200.0, "Steel");
    tag(
        &mut g.common,
        "OTHER_APP",
        vec![
            XDataValue::Integer32(10601),
            XDataValue::String("Bej Kahve".to_string()),
        ],
    );
    doc.add_entity(EntityType::Solid3D(Box::new(g))).unwrap();

    let mut h = cube(1400.0, "Steel");
    named(&mut h.common, "MAT_NAME", "  ");
    named(&mut h.common, "OTHER_APP", "Siyah (renkler)");
    doc.add_entity(EntityType::Solid3D(Box::new(h))).unwrap();
    doc
}

/// The same drawing with every XDATA record removed.
fn untagged(mut doc: CadDocument) -> CadDocument {
    for entity in doc.entities_mut() {
        entity.common_mut().extended_data.clear();
    }
    doc
}

fn material_xdata(apps: &[&str]) -> GlbOptions {
    GlbOptions {
        material_xdata: apps.iter().map(|app| app.to_string()).collect(),
        ..GlbOptions::default()
    }
}

#[test]
fn material_xdata_names_materials_after_the_tagged_string() {
    let (export, glb) = run_export(
        &tagged_parts(),
        &material_xdata(&["MAT_NAME", "OTHER_APP"]),
    );
    let materials = glb.materials_by_name();
    let mut names: Vec<&str> = materials.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "Bej Kahve",
            "Gloss_black",
            "Plain_white",
            "Siyah",
            "Steel",
            "Steel Glossy",
            "inox2",
        ],
        "one material per tagged name; the untagged box keeps its layer name"
    );
    assert_eq!(glb.primitives().len(), 7, "one primitive per material");
    assert_eq!(
        glb.triangles_named("inox2"),
        24,
        "both inox2 boxes, two layers"
    );
    assert_eq!(glb.triangles_named("Steel Glossy"), 12);
    assert_eq!(glb.triangles_named("Steel"), 12);
    assert_eq!(glb.total_triangles(), 8 * 12);
    assert!(
        !materials.contains_key("ignored"),
        "the entity's own tag wins"
    );

    let extras = &materials["Steel Glossy"]["extras"];
    assert_eq!(extras["layer"], "Steel");
    assert_eq!(extras["rgb"], "#FF0000");
    assert_eq!(extras["xdataMaterial"], "Steel Glossy");
    assert_eq!(extras["xdataMaterialSource"], "MAT_NAME");
    assert_eq!(
        materials["Gloss_black"]["extras"]["xdataMaterialSource"],
        "MAT_NAME"
    );
    assert_eq!(
        materials["Bej Kahve"]["extras"]["xdataMaterialSource"],
        "OTHER_APP"
    );
    assert_eq!(
        materials["Siyah"]["extras"]["xdataMaterialSource"],
        "OTHER_APP"
    );
    let plain = materials["Steel"]["extras"].as_object().unwrap();
    assert!(!plain.contains_key("xdataMaterial"));
    assert!(!plain.contains_key("xdataMaterialSource"));

    let reported: HashMap<&str, Option<&str>> = export
        .report
        .materials
        .iter()
        .map(|m| (m.name.as_str(), m.xdata_material.as_deref()))
        .collect();
    assert_eq!(reported["inox2"], Some("inox2"));
    assert_eq!(reported["Steel"], None);
    let report: Value = serde_json::from_str(&export.report.to_json()).unwrap();
    for entry in report["materials"].as_array().unwrap() {
        let expected = if entry["name"] == "Steel" {
            Value::Null
        } else {
            entry["name"].clone()
        };
        assert_eq!(entry["xdata_material"], expected, "{entry}");
    }
}

/// Apps are tried in the listed order, each over the entity and then its
/// inserts from the innermost outwards, before the next app is tried.
#[test]
fn material_xdata_tries_apps_in_order_over_the_insert_chain() {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    add_layer(&mut doc, "Steel", Color::Index(1));
    let mut both = cube(0.0, "Steel");
    named(&mut both.common, "MAT_NAME", "first");
    named(&mut both.common, "OTHER_APP", "second");
    doc.add_entity(EntityType::Solid3D(Box::new(both))).unwrap();
    // OUTER holds an insert of INNER; INNER holds a box tagged by OTHER_APP only.
    let inner_block = add_block(&mut doc, "INNER");
    let mut deep = cube(0.0, "0");
    deep.common.owner_handle = inner_block;
    named(&mut deep.common, "OTHER_APP", "deep other");
    doc.add_entity(EntityType::Solid3D(Box::new(deep))).unwrap();
    let outer_block = add_block(&mut doc, "OUTER");
    let mut inner_insert = Insert::new("INNER", Vector3::new(0.0, 0.0, 0.0));
    inner_insert.common.owner_handle = outer_block;
    named(&mut inner_insert.common, "MAT_NAME", "inner insert");
    doc.add_entity(EntityType::Insert(Box::new(inner_insert))).unwrap();
    let mut outer_insert = Insert::new("OUTER", Vector3::new(500.0, 0.0, 0.0));
    outer_insert.common.layer = "Steel".to_string();
    named(&mut outer_insert.common, "MAT_NAME", "outer insert");
    doc.add_entity(EntityType::Insert(Box::new(outer_insert))).unwrap();

    let names = |apps: &[&str]| {
        let (_, glb) = run_export(&doc, &material_xdata(apps));
        let mut names: Vec<String> = glb.materials_by_name().into_keys().collect();
        names.sort_unstable();
        names
    };
    assert_eq!(
        names(&["MAT_NAME", "OTHER_APP"]),
        ["first", "inner insert"]
    );
    assert_eq!(
        names(&["OTHER_APP", "MAT_NAME"]),
        ["deep other", "second"]
    );
    assert_eq!(names(&["OTHER_APP"]), ["deep other", "second"]);
}

#[test]
fn material_xdata_leaves_untagged_drawings_byte_identical() {
    let plain = untagged(tagged_parts());
    let before = export_document(&plain, &GlbOptions::default());
    let with_flag = export_document(&plain, &material_xdata(&["MAT_NAME", "OTHER_APP"]));
    assert_eq!(
        before.glb, with_flag.glb,
        "no tags: same bytes with the option"
    );
    let cabinet_before = export_document(&cabinet(), &GlbOptions::default());
    let cabinet_after = export_document(&cabinet(), &material_xdata(&["MAT_NAME"]));
    assert_eq!(cabinet_before.glb, cabinet_after.glb);
}

#[test]
fn material_xdata_is_ignored_without_the_option() {
    let tagged = export_document(&tagged_parts(), &GlbOptions::default());
    let plain = export_document(&untagged(tagged_parts()), &GlbOptions::default());
    assert_eq!(tagged.glb, plain.glb, "default output does not read XDATA");
    assert!(tagged
        .report
        .materials
        .iter()
        .all(|material| material.xdata_material.is_none()));
}

// ---------------------------------------------------------------- 3DFACE

/// Millimetre drawing of loose 3D faces, as mirror and furniture models
/// are built.
///
/// | Face | Layer | Corners | Triangles |
/// |------|-------|---------|-----------|
/// | upright quad 100 x 200 in x-z, fourth edge invisible | Glass (ACI 4) | 4 | 2 |
/// | triangle (fourth corner = third) | Glass | 3 | 1 |
/// | quad tagged MAT_NAME "Ayna" | Glass | 4 | 2 |
/// | collapsed face, all corners on one point | Glass | 4 | 0 |
fn loose_faces() -> CadDocument {
    let mut doc = CadDocument::new();
    doc.header.insertion_units = 4;
    add_layer(&mut doc, "Glass", Color::Index(4));
    let point = Vector3::new;
    let mut quad = Face3D::new(
        point(0.0, 0.0, 0.0),
        point(100.0, 0.0, 0.0),
        point(100.0, 0.0, 200.0),
        point(0.0, 0.0, 200.0),
    );
    quad.invisible_edges.set_fourth_invisible(true);
    quad.common.layer = "Glass".to_string();
    doc.add_entity(EntityType::Face3D(Box::new(quad))).unwrap();

    let mut triangle = Face3D::triangle(
        point(200.0, 0.0, 0.0),
        point(300.0, 0.0, 0.0),
        point(200.0, 0.0, 100.0),
    );
    triangle.common.layer = "Glass".to_string();
    doc.add_entity(EntityType::Face3D(Box::new(triangle))).unwrap();

    let mut tagged = Face3D::new(
        point(400.0, 0.0, 0.0),
        point(500.0, 0.0, 0.0),
        point(500.0, 50.0, 0.0),
        point(400.0, 50.0, 0.0),
    );
    tagged.common.layer = "Glass".to_string();
    named(&mut tagged.common, "MAT_NAME", "Ayna");
    doc.add_entity(EntityType::Face3D(Box::new(tagged))).unwrap();

    let p = point(600.0, 0.0, 0.0);
    let mut collapsed = Face3D::new(p, p, p, p);
    collapsed.common.layer = "Glass".to_string();
    doc.add_entity(EntityType::Face3D(Box::new(collapsed))).unwrap();
    doc
}

#[test]
fn face3d_entities_are_written_as_double_sided_triangles() {
    let (export, glb) = run_export(&loose_faces(), &GlbOptions::default());
    assert_eq!(
        export.report.triangle_count, 5,
        "2 + 1 + 2, the collapsed face adds none"
    );
    assert!(
        export.report.dropped.iter().all(|d| d.kind != "Face3D"),
        "no 3DFACE is dropped: {:?}",
        export.report.dropped
    );
    let materials = glb.materials_by_name();
    assert_eq!(
        materials["Glass"]["doubleSided"], true,
        "3DFACE winding is not reliable"
    );
    assert_eq!(glb.triangles_named("Glass"), 5);

    // Every normal is a unit vector perpendicular to its face: the upright
    // faces lie in the drawing's x-z plane, so glTF z; the tagged one is
    // flat, so glTF y.
    let primitive = glb.primitive_named("Glass");
    let normals = glb.floats(primitive["attributes"]["NORMAL"].as_u64().unwrap(), 3);
    for normal in &normals {
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        assert!((length - 1.0).abs() < 1e-5, "unit normal {normal:?}");
        assert!(
            normal[0].abs() < 1e-5 && (normal[1].abs() > 0.99999 || normal[2].abs() > 0.99999),
            "face normal {normal:?}"
        );
    }
    let (min, max) = glb.position_bounds();
    assert_vec_close(min, [0.0, 0.0, -0.05], 1e-6, "min");
    assert_vec_close(max, [0.5, 0.2, 0.0], 1e-6, "max");
}

#[test]
fn face3d_entities_take_material_names_from_xdata() {
    let (export, glb) = run_export(&loose_faces(), &material_xdata(&["MAT_NAME"]));
    assert_eq!(export.report.triangle_count, 5);
    assert_eq!(glb.triangles_named("Glass"), 3);
    assert_eq!(glb.triangles_named("Ayna"), 2);
    let materials = glb.materials_by_name();
    assert_eq!(materials["Ayna"]["extras"]["xdataMaterial"], "Ayna");
    assert_eq!(materials["Ayna"]["doubleSided"], true);
}
