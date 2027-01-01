//! A complex linetype whose shapes come from an SHX file that is not
//! available must still draw its curve. The dashes are kept and the shapes
//! left out; a linetype made of shapes and gaps only, which would draw
//! nothing once its shapes are gone, is drawn continuous. The font is
//! reported in `Scene::missing_fonts`, not as a skipped entity.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Line, LwPolyline};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::{
    LineType, LineTypeComplexContent, LineTypeComplexData, LineTypeElement, TextStyle,
};
use acadrust::types::Vector2;
use acadrust::CadDocument;

/// Adds a shape-file text style for `font_file` and returns its handle.
/// Shape-file styles have no name in real drawings.
fn shape_style(doc: &mut CadDocument, name: &str, font_file: &str) -> acadrust::types::Handle {
    let mut style = TextStyle::new(name);
    style.handle = doc.allocate_handle();
    style.font_file = font_file.to_string();
    style.is_shape_file = true;
    let handle = style.handle;
    doc.text_styles.add(style).unwrap();
    handle
}

fn shape_mark(length: f64, style: acadrust::types::Handle) -> LineTypeElement {
    let mut element = LineTypeElement {
        length,
        complex: None,
    };
    element.complex = Some(LineTypeComplexData {
        content: LineTypeComplexContent::Shape { shape_number: 132 },
        style_handle: style,
        scale: 0.5,
        ..LineTypeComplexData::default()
    });
    element
}

fn add_linetype(doc: &mut CadDocument, name: &str, elements: Vec<LineTypeElement>) {
    let mut linetype = LineType::new(name);
    linetype.pattern_length = elements.iter().map(|element| element.length.abs()).sum();
    linetype.elements = elements;
    doc.line_types.add(linetype).unwrap();
}

fn line(doc: &mut CadDocument, linetype: &str, length: f64) {
    let mut line = Line::from_coords(0.0, 0.0, 0.0, length, 0.0, 0.0);
    line.common.linetype = linetype.to_string();
    doc.add_entity(EntityType::Line(line)).unwrap();
}

fn font_skips(scene: &acadrust::render::Scene) -> Vec<String> {
    scene
        .skipped
        .iter()
        .filter(|entry| entry.reason.contains("font"))
        .map(|entry| format!("{}: {}", entry.kind, entry.reason))
        .collect()
}

#[test]
fn dashes_are_kept_when_the_shape_font_is_missing() {
    // Dash 2, shape on a gap of 1, gap 1: period 4, five repeats on 20.
    let mut doc = CadDocument::new();
    let style = shape_style(&mut doc, "SHAPES_1", "missing_shapes.shx");
    add_linetype(
        &mut doc,
        "FENCE",
        vec![
            LineTypeElement::dash(2.0),
            shape_mark(-1.0, style),
            LineTypeElement::space(1.0),
        ],
    );
    line(&mut doc, "FENCE", 20.0);
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(font_skips(&scene), Vec::<String>::new());
    // The repeats cover the line: half a dash at each end, four between.
    assert_eq!(scene.strokes.len(), 6, "one stroke per dash");
    for (index, stroke) in scene.strokes.iter().enumerate() {
        assert!(!stroke.dot);
        let length = (stroke.points[1] - stroke.points[0]).length();
        let expected = if index == 0 || index == 5 { 1.0 } else { 2.0 };
        assert!((length - expected).abs() < 1e-9, "dash length {length}");
        assert!(stroke.points.iter().all(|point| point.y.abs() < 1e-9));
    }
    assert_eq!(scene.missing_fonts, vec!["missing_shapes.shx".to_string()]);
}

#[test]
fn shapes_only_linetype_is_drawn_continuous_when_the_font_is_missing() {
    let mut doc = CadDocument::new();
    let style = shape_style(&mut doc, "", "missing_shapes.shx");
    add_linetype(
        &mut doc,
        "MARKS",
        vec![shape_mark(-0.5, style), LineTypeElement::space(0.5)],
    );
    let mut poly = LwPolyline::from_points(vec![
        Vector2::new(0.0, 0.0),
        Vector2::new(10.0, 0.0),
        Vector2::new(10.0, 10.0),
    ]);
    poly.common.linetype = "MARKS".to_string();
    doc.add_entity(EntityType::LwPolyline(poly)).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(font_skips(&scene), Vec::<String>::new());
    assert_eq!(scene.strokes.len(), 1, "one continuous stroke");
    let points = &scene.strokes[0].points;
    assert_eq!(points.len(), 3);
    assert!((points[2].y - 10.0).abs() < 1e-9);
    assert_eq!(scene.missing_fonts, vec!["missing_shapes.shx".to_string()]);
}

#[test]
fn dot_and_shapes_linetype_is_drawn_continuous_when_the_font_is_missing() {
    // The usual shape linetype: a dot, then shapes on the gaps. Without
    // its shapes it would draw a sparse row of dots.
    let mut doc = CadDocument::new();
    let style = shape_style(&mut doc, "", "missing_shapes.shx");
    add_linetype(
        &mut doc,
        "ZIGZAG",
        vec![
            LineTypeElement::dot(),
            shape_mark(-0.2, style),
            shape_mark(-0.4, style),
            LineTypeElement::space(0.2),
        ],
    );
    line(&mut doc, "ZIGZAG", 100.0);
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(font_skips(&scene), Vec::<String>::new());
    assert_eq!(scene.strokes.len(), 1, "one continuous stroke");
    assert!(!scene.strokes[0].dot);
    assert!((scene.strokes[0].points[1].x - 100.0).abs() < 1e-9);
}

#[test]
fn dotted_linetype_without_shapes_stays_dotted() {
    let mut doc = CadDocument::new();
    add_linetype(
        &mut doc,
        "DOTS",
        vec![LineTypeElement::dot(), LineTypeElement::space(1.0)],
    );
    line(&mut doc, "DOTS", 10.0);
    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.strokes.len() > 1);
    assert!(scene.strokes.iter().all(|stroke| stroke.dot));
    assert!(scene.missing_fonts.is_empty());
}

#[test]
fn missing_font_is_reported_once() {
    let mut doc = CadDocument::new();
    let style = shape_style(&mut doc, "SHAPES_1", "Missing_Shapes.SHX");
    add_linetype(
        &mut doc,
        "FENCE",
        vec![LineTypeElement::dash(2.0), shape_mark(-1.0, style)],
    );
    for _ in 0..3 {
        line(&mut doc, "FENCE", 30.0);
    }
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(font_skips(&scene), Vec::<String>::new());
    // Ten repeats of 3 on each line of 30: half a dash at each end, nine
    // between.
    assert_eq!(scene.strokes.len(), 33);
    assert_eq!(scene.missing_fonts, vec!["missing_shapes.shx".to_string()]);
}
