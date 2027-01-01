//! Display rules that reach the renderer through files: a plot style table
//! found on disk beside the drawing, and the material of an entity read back
//! from DWG and DXF.
#![cfg(feature = "render")]

use std::io::{Cursor, Write};

use acadrust::entities::{EntityType, Face3D, Line};
use acadrust::objects::{Material, MaterialColor, ObjectType};
use acadrust::render::{
    compile, parse_plot_style_table, CompileOptions, DisplaySpace, PlotStyleColor, Scene,
    StandardVisualStyle, VisualStyleRequest,
};
use acadrust::types::{Color, DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

/// A colour-dependent plot style table whose colour 1 plots green, 0.5 mm
/// wide; the other colours plot as they are.
fn table_file() -> Vec<u8> {
    use std::fmt::Write as _;
    let mut text = String::from("description=\"\naci_table_available=TRUE\nplot_style{\n");
    for style in 0..255 {
        let (color, lineweight) = if style == 0 {
            (i64::from(0xC2_00_C8_00_u32 as i32), 2)
        } else {
            (-1, 0)
        };
        writeln!(
            text,
            " {style}{{\n  name=\"Color_{}\n  color={color}\n  screen=100\n  lineweight={lineweight}\n }}",
            style + 1
        )
        .unwrap();
    }
    text.push_str("}\ncustom_lineweight_table{\n 0=0.25\n 1=0.5\n}\n");
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(text.as_bytes()).unwrap();
    encoder.write_all(&[0]).unwrap();
    let stream = encoder.finish().unwrap();
    let mut file = b"PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec".to_vec();
    file.extend_from_slice(&0_u32.to_le_bytes());
    file.extend_from_slice(&(text.len() as u32 + 1).to_le_bytes());
    file.extend_from_slice(&(stream.len() as u32).to_le_bytes());
    file.extend_from_slice(&stream);
    file
}

fn stroke_of(scene: &Scene, source: Handle) -> ([u8; 3], f64) {
    let stroke = scene
        .strokes
        .iter()
        .find(|stroke| stroke.source.handle == source)
        .expect("stroke");
    (stroke.style.rgb, stroke.style.lineweight_mm)
}

#[test]
fn a_plot_style_table_is_found_in_the_resource_folders() {
    let table = parse_plot_style_table(&table_file()).unwrap();
    assert_eq!(
        table.for_aci(1).unwrap().color,
        PlotStyleColor::Rgb([0, 200, 0])
    );
    assert_eq!(table.for_aci(1).unwrap().lineweight_mm, Some(0.5));

    let folder = std::env::temp_dir().join(format!("acadrust-plot-style-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("Plot Styles")).unwrap();
    std::fs::write(folder.join("Plot Styles").join("Site.ctb"), table_file()).unwrap();

    let mut doc = CadDocument::new();
    doc.header.lineweight_display = true;
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.color = Color::Index(1);
    let line = doc
        .add_entity_to_layout(EntityType::Line(line), "Layout1")
        .unwrap();
    let layout = doc
        .objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::Layout(layout) if layout.name == "Layout1" => Some(layout),
            _ => None,
        })
        .unwrap();
    layout.paper_width = 210.0;
    layout.paper_height = 297.0;
    layout.plot_paper_units = 1;
    // The path of the machine that saved the drawing.
    layout.plot_style_sheet = "C:\\Users\\cad\\Plot Styles\\SITE.CTB".to_string();
    layout.plot_flags.show_plot_styles = true;
    let mut options = CompileOptions {
        space: DisplaySpace::Layout("Layout1".to_string()),
        ..CompileOptions::default()
    };
    // Not found: the colours stay and the table is reported.
    let scene = compile(&doc, &options);
    assert_eq!(stroke_of(&scene, line).0, [255, 0, 0]);
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.kind == "PlotStyleTable" && entry.reason.contains("SITE.CTB")));
    options.resource_dirs.push(folder.clone());
    let scene = compile(&doc, &options);
    assert_eq!(stroke_of(&scene, line), ([0, 200, 0], 0.5));
    assert!(scene
        .skipped
        .iter()
        .all(|entry| entry.kind != "PlotStyleTable"));
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A red face with a material whose diffuse colour is teal.
fn document_with_material() -> (CadDocument, Handle) {
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1032;
    let mut material = Material::new();
    material.name = "Pool".to_string();
    material.handle = doc.allocate_handle();
    material.diffuse_color = MaterialColor {
        flag: 1,
        factor: 1.0,
        rgb: Some(0xC2_33_EA_C4_u32 as i32),
    };
    let handle = material.handle;
    doc.objects
        .insert(handle, ObjectType::Material(Box::new(material)));
    let mut face = Face3D::new(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(4.0, 0.0, 0.0),
        Vector3::new(4.0, 4.0, 0.0),
        Vector3::new(0.0, 4.0, 0.0),
    );
    face.common.color = Color::Index(1);
    face.common.material_flags = 3;
    face.common.material_handle = Some(handle);
    let face = doc.add_entity(EntityType::Face3D(Box::new(face))).unwrap();
    (doc, face)
}

fn face_rgb(doc: &CadDocument, kind: StandardVisualStyle) -> [u8; 3] {
    let options = CompileOptions {
        visual_style: VisualStyleRequest::Standard(kind),
        ..CompileOptions::default()
    };
    let scene = compile(doc, &options);
    assert_eq!(scene.fills.len(), 1);
    scene.fills[0].style.rgb
}

#[test]
fn the_material_of_an_entity_survives_dwg_and_shows_in_realistic() {
    let (doc, _face) = document_with_material();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(
        face_rgb(&read, StandardVisualStyle::Realistic),
        [0x33, 0xEA, 0xC4]
    );
    assert_eq!(
        face_rgb(&read, StandardVisualStyle::Conceptual),
        [255, 0, 0]
    );
}

#[test]
fn the_material_of_an_entity_survives_dxf_and_shows_in_realistic() {
    let (doc, _face) = document_with_material();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let read = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    assert_eq!(
        face_rgb(&read, StandardVisualStyle::Realistic),
        [0x33, 0xEA, 0xC4]
    );
    assert_eq!(
        face_rgb(&read, StandardVisualStyle::Conceptual),
        [255, 0, 0]
    );
}
