//! Complex linetypes whose shapes come from two shape files. Shape-file styles
//! have no name, so only their handles tell them apart.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Line};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::{
    LineType, LineTypeComplexContent, LineTypeComplexData, LineTypeElement, TextStyle,
};
use acadrust::types::Vector3;
use acadrust::{CadDocument, TableEntry};

/// How far each file's shape 1 reaches above its line.
fn highest(doc: &CadDocument, dir: &std::path::Path) -> f64 {
    let options = CompileOptions { font_dirs: vec![dir.to_path_buf()], ..CompileOptions::default() };
    compile(doc, &options)
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .map(|p| p.y)
        .fold(0.0, f64::max)
}

#[test]
fn each_linetype_draws_the_shape_of_its_own_file() {
    let dir = std::env::temp_dir().join("acadrust-two-shape-files");
    std::fs::create_dir_all(&dir).unwrap();
    // Shape 1: a stroke straight up, 2 units in one file and 7 in the other.
    std::fs::write(dir.join("short.shp"), "*1,2,UP\n024,0\n").unwrap();
    std::fs::write(dir.join("tall.shp"), "*1,2,UP\n074,0\n").unwrap();

    let drawn = |file: &str| {
        let mut doc = CadDocument::new();
        let mut styles = Vec::new();
        for font in ["short.shp", "tall.shp"] {
            let mut style = TextStyle::new("");
            style.font_file = font.into();
            style.is_shape_file = true;
            let handle = doc.allocate_handle();
            style.set_handle(handle);
            doc.text_styles.add_allow_duplicate(style);
            styles.push((font, handle));
        }
        let handle = styles.iter().find(|s| s.0 == file).unwrap().1;
        let mut linetype = LineType::new("MARKED");
        let mark = LineTypeElement {
            length: 5.0,
            complex: Some(LineTypeComplexData {
                content: LineTypeComplexContent::Shape { shape_number: 1 },
                style_handle: handle,
                scale: 1.0,
                ..LineTypeComplexData::default()
            }),
        };
        linetype.add_element(mark);
        linetype.add_element(LineTypeElement::space(5.0));
        linetype.set_handle(doc.allocate_handle());
        doc.line_types.add(linetype).unwrap();
        let mut line = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(40.0, 0.0, 0.0));
        line.common.linetype = "MARKED".into();
        doc.add_entity(EntityType::Line(line)).unwrap();
        highest(&doc, &dir)
    };

    // Wherever on the line a shape is anchored, five units separate the two.
    let (short, tall) = (drawn("short.shp"), drawn("tall.shp"));
    assert!((tall - short - 5.0).abs() < 1e-6, "short {short}, tall {tall}");
}

#[test]
fn a_shape_whose_style_is_missing_is_reported() {
    let mut doc = CadDocument::new();
    let mut linetype = LineType::new("MARKED");
    linetype.add_element(LineTypeElement {
        length: 5.0,
        complex: Some(LineTypeComplexData {
            content: LineTypeComplexContent::Shape { shape_number: 1 },
            style_handle: acadrust::types::Handle::new(0xFFFF),
            ..LineTypeComplexData::default()
        }),
    });
    linetype.set_handle(doc.allocate_handle());
    doc.line_types.add(linetype).unwrap();
    let mut line = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(40.0, 0.0, 0.0));
    line.common.linetype = "MARKED".into();
    doc.add_entity(EntityType::Line(line)).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(scene.missing_fonts.len(), 1, "{:?}", scene.missing_fonts);
}
