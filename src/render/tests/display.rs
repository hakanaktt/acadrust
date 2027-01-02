//! What a viewer shows beyond the entities' own properties: materials in the
//! visual styles that display them, the sheet of a layout that was never
//! opened, the linetype scale variables, lineweight display, plot styles and
//! the geographic marker.

use super::{add_dashed, add_layer, doc, layout, model_window};
use crate::document::CadDocument;
use crate::entities::{EntityType, Face3D, Insert, Line};
use crate::objects::{Material, MaterialColor, ObjectType};
use crate::render::{
    compile, CompileOptions, Scene, StandardVisualStyle, Stroke, VisualStyleRequest,
};
use crate::tables::{BlockRecord, TableEntry};
use crate::types::{Color, Handle, Vector3};

// --- 1. materials -------------------------------------------------------------

/// A material whose diffuse colour is its own (`rgb`) or the object's.
fn add_material(doc: &mut CadDocument, name: &str, rgb: Option<[u8; 3]>, opacity: f64) -> Handle {
    let mut material = Material::new();
    material.name = name.to_string();
    material.handle = doc.allocate_handle();
    if let Some([r, g, b]) = rgb {
        // An `AcCmEntityColor` word: method byte 0xC2, then red, green, blue.
        let word = 0xC200_0000_u32 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
        material.diffuse_color = MaterialColor {
            flag: 1,
            factor: 1.0,
            rgb: Some(word as i32),
        };
    }
    material.opacity_percent = opacity;
    let handle = material.handle;
    doc.objects
        .insert(handle, ObjectType::Material(Box::new(material)));
    handle
}

fn face(material: Option<Handle>) -> Face3D {
    let mut face = Face3D::new(
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(4.0, 0.0, 0.0),
        Vector3::new(4.0, 4.0, 0.0),
        Vector3::new(0.0, 4.0, 0.0),
    );
    face.common.color = Color::Index(1);
    if let Some(handle) = material {
        face.common.material_flags = 3;
        face.common.material_handle = Some(handle);
    }
    face
}

fn styled(kind: StandardVisualStyle) -> CompileOptions {
    CompileOptions {
        visual_style: VisualStyleRequest::Standard(kind),
        ..CompileOptions::default()
    }
}

fn fill_of(scene: &Scene, source: Handle) -> ([u8; 3], f32) {
    let fill = scene
        .fills
        .iter()
        .find(|fill| fill.source.selected_by(source))
        .unwrap_or_else(|| panic!("no fill of {source:?}"));
    (fill.style.rgb, fill.style.opacity)
}

#[test]
fn a_style_that_shows_materials_paints_faces_with_the_diffuse_colour() {
    let mut doc = doc();
    let teal = add_material(&mut doc, "Pool", Some([51, 234, 196]), 1.0);
    let with = doc
        .add_entity(EntityType::Face3D(Box::new(face(Some(teal)))))
        .unwrap();
    let without = doc.add_entity(EntityType::Face3D(Box::new(face(None)))).unwrap();
    for kind in [
        StandardVisualStyle::Realistic,
        StandardVisualStyle::Shaded,
        StandardVisualStyle::ShadedWithEdges,
    ] {
        let scene = compile(&doc, &styled(kind));
        assert_eq!(fill_of(&scene, with).0, [51, 234, 196], "{kind:?}");
        assert_eq!(fill_of(&scene, without).0, [255, 0, 0], "{kind:?}");
    }
    // Conceptual and the classic shade modes show the object colour.
    for kind in [
        StandardVisualStyle::Conceptual,
        StandardVisualStyle::GouraudShaded,
        StandardVisualStyle::FlatShaded,
    ] {
        let scene = compile(&doc, &styled(kind));
        assert_eq!(fill_of(&scene, with).0, [255, 0, 0], "{kind:?}");
    }
}

#[test]
fn a_material_by_object_keeps_the_colour_and_its_opacity_shows() {
    let mut doc = doc();
    let global = add_material(&mut doc, "Global", None, 1.0);
    let glass = add_material(&mut doc, "Glass", None, 0.25);
    let bulb = add_material(&mut doc, "Bulb", Some([10, 20, 30]), 0.0);
    let plain = doc
        .add_entity(EntityType::Face3D(Box::new(face(Some(global)))))
        .unwrap();
    let clear = doc
        .add_entity(EntityType::Face3D(Box::new(face(Some(glass)))))
        .unwrap();
    let lamp = doc
        .add_entity(EntityType::Face3D(Box::new(face(Some(bulb)))))
        .unwrap();
    let scene = compile(&doc, &styled(StandardVisualStyle::Realistic));
    assert_eq!(fill_of(&scene, plain), ([255, 0, 0], 1.0));
    assert_eq!(fill_of(&scene, clear), ([255, 0, 0], 0.25));
    // A fully transparent material stays faintly visible.
    let (rgb, opacity) = fill_of(&scene, lamp);
    assert_eq!(rgb, [10, 20, 30]);
    assert!((opacity - 0.1).abs() < 1e-6, "{opacity}");
}

#[test]
fn material_by_layer_and_by_block_resolve_through_the_layer_and_the_insert() {
    let mut doc = doc();
    let green = add_material(&mut doc, "Green", Some([0, 200, 0]), 1.0);
    let blue = add_material(&mut doc, "Blue", Some([0, 0, 200]), 1.0);
    add_layer(&mut doc, "Stone", Color::Index(2));
    doc.layers.get_mut("Stone").unwrap().material = green;
    // ByLayer (flags 0): the material of the layer.
    let mut by_layer = face(None);
    by_layer.common.layer = "Stone".to_string();
    let by_layer = doc.add_entity(EntityType::Face3D(Box::new(by_layer))).unwrap();
    // ByBlock (flags 1) inside a block: the material of the insert.
    let mut record = BlockRecord::new("Part");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    let mut nested = face(None);
    nested.common.material_flags = 1;
    nested.common.owner_handle = block;
    doc.add_entity(EntityType::Face3D(Box::new(nested))).unwrap();
    let mut insert = Insert::new("Part", Vector3::new(10.0, 0.0, 0.0));
    insert.common.material_flags = 3;
    insert.common.material_handle = Some(blue);
    let insert = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let scene = compile(&doc, &styled(StandardVisualStyle::Realistic));
    assert_eq!(fill_of(&scene, by_layer).0, [0, 200, 0]);
    assert_eq!(fill_of(&scene, insert).0, [0, 0, 200]);
}

#[test]
fn a_style_object_says_whether_it_shows_materials() {
    use crate::objects::{VisualStyle, VisualStyleProperty, VisualStylePropertyValue};
    let mut doc = doc();
    let teal = add_material(&mut doc, "Pool", Some([51, 234, 196]), 1.0);
    let with = doc
        .add_entity(EntityType::Face3D(Box::new(face(Some(teal)))))
        .unwrap();
    // A custom shaded style; property 25 holds its display flags.
    let style_with = |doc: &mut CadDocument, flags: i32| {
        let mut style = VisualStyle::new();
        style.description = "Mine".to_string();
        style.style_type = 2;
        style.face_lighting_model = 2;
        style.face_color_mode = 1;
        style.properties = (0..28)
            .map(|index| VisualStyleProperty {
                value: VisualStylePropertyValue::Long(if index == 25 { flags } else { 0 }),
                enabled: 1,
            })
            .collect();
        style.handle = doc.allocate_handle();
        let handle = style.handle;
        doc.objects
            .insert(handle, ObjectType::VisualStyle(style));
        handle
    };
    for (flags, rgb) in [(13, [51, 234, 196]), (5, [51, 234, 196]), (1, [255, 0, 0])] {
        let style = style_with(&mut doc, flags);
        let options = CompileOptions {
            visual_style: VisualStyleRequest::Object(style),
            ..CompileOptions::default()
        };
        let scene = compile(&doc, &options);
        assert_eq!(scene.visual_style.materials, flags & 4 != 0);
        assert_eq!(fill_of(&scene, with).0, rgb, "display flags {flags}");
    }
}

// --- 2. a layout that was never opened ---------------------------------------

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_layout_never_opened_shows_the_default_sheet() {
    let mut doc = doc();
    // Imperial: Letter, landscape, a quarter inch of margin, in inches.
    doc.header.measurement = 0;
    let paper = compile(&doc, &layout("Layout1")).paper.unwrap();
    assert!(close(paper.min.x, -0.25) && close(paper.min.y, -0.25), "{paper:?}");
    assert!(close(paper.max.x, 10.75) && close(paper.max.y, 8.25), "{paper:?}");
    assert!(close(paper.printable_min.x, 0.0) && close(paper.printable_min.y, 0.0));
    assert!(close(paper.printable_max.x, 10.5) && close(paper.printable_max.y, 8.0));
    // Metric: ISO A4, landscape, in millimetres.
    doc.header.measurement = 1;
    let paper = compile(&doc, &layout("Layout1")).paper.unwrap();
    let margin = 25.4 / 6.0;
    assert!(close(paper.min.x, -margin) && close(paper.min.y, -margin), "{paper:?}");
    assert!(close(paper.max.x, 297.0 - margin) && close(paper.max.y, 210.0 - margin));
    assert!(close(paper.printable_max.x, 297.0 - 2.0 * margin));
    // The caller may leave it out.
    let options = CompileOptions {
        unopened_layout_sheet: false,
        ..layout("Layout1")
    };
    assert!(compile(&doc, &options).paper.is_none());
}

#[test]
fn a_layout_with_entities_and_no_paper_size_gets_no_sheet() {
    let mut doc = doc();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 10.0, 0.0, 0.0,
    )))
    .unwrap();
    doc.add_entity_to_layout(
        EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 5000.0, 0.0, 0.0)),
        "Layout1",
    )
    .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    assert!(scene.paper.is_none());
    // Nor a viewport: the one line of the layout is all there is.
    assert_eq!(scene.strokes.len(), 1);
}

#[test]
fn a_layout_never_opened_shows_the_model_in_a_default_viewport() {
    let mut doc = doc();
    doc.header.measurement = 0;
    let line = doc
        .add_entity(EntityType::Line(Line::from_coords(
            100.0, 100.0, 0.0, 300.0, 200.0, 0.0,
        )))
        .unwrap();
    let scene = compile(&doc, &layout("Layout1"));
    // The viewport: 80 % of the printable area (10.5 by 8), centred on it.
    let frame: Vec<&Stroke> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.handle.is_null())
        .collect();
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for point in frame.iter().flat_map(|stroke| &stroke.points) {
        low = [low[0].min(point.x), low[1].min(point.y)];
        high = [high[0].max(point.x), high[1].max(point.y)];
    }
    assert!(!frame.is_empty(), "no viewport frame");
    assert!(close(low[0], 1.05) && close(low[1], 0.8), "{low:?}");
    assert!(close(high[0], 9.45) && close(high[1], 7.2), "{high:?}");
    // The model, fitted to its extents: centred, with AutoCAD's margin.
    let shown: Vec<&Stroke> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.selected_by(line))
        .collect();
    assert_eq!(shown.len(), 1);
    let (start, end) = (shown[0].points[0], shown[0].points[1]);
    assert!(close((start.x + end.x) / 2.0, 5.25) && close((start.y + end.y) / 2.0, 4.0));
    let view_height = (200.0 / (8.4 / 6.4)) * (9.254_129_106_571_316 / (12.0 * 6.4 / 8.4));
    assert!(close(end.x - start.x, 200.0 * 6.4 / view_height), "{start:?} {end:?}");

    let options = CompileOptions {
        unopened_layout_viewport: false,
        ..layout("Layout1")
    };
    let scene = compile(&doc, &options);
    assert!(scene.paper.is_some());
    assert!(scene.strokes.is_empty());
}

// --- 3. linetype scales --------------------------------------------------------

fn dashed_line(doc: &mut CadDocument, length: f64) -> Handle {
    let mut line = Line::from_coords(0.0, 0.0, 0.0, length, 0.0, 0.0);
    line.common.linetype = "DASHED".to_string();
    doc.add_entity(EntityType::Line(line)).unwrap()
}

/// The longest dash of `source`: a whole one, whatever the ends were cut to.
fn whole_dash(scene: &Scene, source: Handle) -> f64 {
    scene
        .strokes
        .iter()
        .filter(|stroke| stroke.source.selected_by(source) && !stroke.dot)
        .map(|stroke| (stroke.points[stroke.points.len() - 1] - stroke.points[0]).length())
        .fold(0.0, f64::max)
}

#[test]
fn msltscale_scales_model_dashes_by_the_annotation_scale() {
    let mut doc = doc();
    add_dashed(&mut doc);
    doc.header.linetype_scale = 1.0;
    let line = dashed_line(&mut doc, 1000.0);
    doc.header.current_annotation_scale = "1:50".to_string();
    doc.header.annotation_scale_value = 0.02;
    // A drawing that does not store the variable has its initial value, 1.
    let scene = compile(&doc, &CompileOptions::default());
    assert!(close(whole_dash(&scene, line), 50.0), "{}", whole_dash(&scene, line));
    assert!(doc.set_drawing_variable("MSLTSCALE", "0"));
    let scene = compile(&doc, &CompileOptions::default());
    assert!(close(whole_dash(&scene, line), 1.0));
    assert!(doc.set_drawing_variable("MSLTSCALE", "1"));
    let scene = compile(&doc, &CompileOptions::default());
    assert!(close(whole_dash(&scene, line), 50.0));
    // LTSCALE and the entity's own scale (CELTSCALE when it was drawn)
    // multiply with it.
    doc.header.linetype_scale = 2.0;
    if let Some(EntityType::Line(line)) = doc.get_entity_mut(line) {
        line.common.linetype_scale = 0.5;
    }
    let extra = {
        let mut line = Line::from_coords(0.0, 5.0, 0.0, 6000.0, 5.0, 0.0);
        line.common.linetype = "DASHED".to_string();
        line.common.linetype_scale = 3.0;
        doc.add_entity(EntityType::Line(line)).unwrap()
    };
    let scene = compile(&doc, &CompileOptions::default());
    assert!(close(whole_dash(&scene, line), 50.0));
    assert!(close(whole_dash(&scene, extra), 300.0));
    // At 1:1 the variable changes nothing.
    doc.header.current_annotation_scale = "1:1".to_string();
    doc.header.annotation_scale_value = 1.0;
    let scene = compile(&doc, &CompileOptions::default());
    assert!(close(whole_dash(&scene, extra), 6.0));
}

#[test]
fn msltscale_is_off_in_a_drawing_older_than_the_variable() {
    let mut doc = doc();
    add_dashed(&mut doc);
    doc.header.linetype_scale = 1.0;
    let line = dashed_line(&mut doc, 1000.0);
    doc.header.current_annotation_scale = "1:50".to_string();
    doc.header.annotation_scale_value = 0.02;
    // AC1021 is the format of AutoCAD 2007 too, which had no such variable.
    for version in [
        crate::types::DxfVersion::AC1018,
        crate::types::DxfVersion::AC1021,
    ] {
        doc.version = version;
        let scene = compile(&doc, &CompileOptions::default());
        assert!(close(whole_dash(&scene, line), 1.0), "{version:?}");
    }
    doc.version = crate::types::DxfVersion::AC1024;
    let scene = compile(&doc, &CompileOptions::default());
    assert!(close(whole_dash(&scene, line), 50.0));
    // What the drawing stores wins over its format.
    doc.version = crate::types::DxfVersion::AC1021;
    assert!(doc.set_drawing_variable("MSLTSCALE", "1"));
    let scene = compile(&doc, &CompileOptions::default());
    assert!(close(whole_dash(&scene, line), 50.0));
}

#[test]
fn viewport_dashes_follow_psltscale_not_the_model_annotation_scale() {
    let mut doc = doc();
    add_dashed(&mut doc);
    doc.header.linetype_scale = 1.0;
    let line = dashed_line(&mut doc, 1000.0);
    doc.header.current_annotation_scale = "1:50".to_string();
    doc.header.annotation_scale_value = 0.02;
    // 1000 model units on 100 of paper.
    let mut window = model_window(Vector3::new(50.0, 0.0, 0.0), 100.0, 20.0, 200.0);
    window.view_center = Vector3::new(500.0, 0.0, 0.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(window)), "Layout1")
        .unwrap();
    doc.header.paper_space_linetype_scaling = true;
    let scene = compile(&doc, &layout("Layout1"));
    assert!(close(whole_dash(&scene, line), 1.0), "{}", whole_dash(&scene, line));
    doc.header.paper_space_linetype_scaling = false;
    let scene = compile(&doc, &layout("Layout1"));
    assert!(close(whole_dash(&scene, line), 0.1), "{}", whole_dash(&scene, line));
}

#[test]
fn a_layout_that_is_not_the_active_one_keeps_its_own_psltscale() {
    let mut doc = doc();
    add_dashed(&mut doc);
    doc.header.linetype_scale = 1.0;
    let line = dashed_line(&mut doc, 1000.0);
    doc.add_layout("Other").unwrap();
    let mut window = model_window(Vector3::new(50.0, 0.0, 0.0), 100.0, 20.0, 200.0);
    window.view_center = Vector3::new(500.0, 0.0, 0.0);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(window)), "Other")
        .unwrap();
    // PSLTSCALE of the header is that of the active layout; every other
    // layout stores its own in bit 1 of its flags.
    doc.header.paper_space_linetype_scaling = false;
    let set = |doc: &mut CadDocument, flags: i16| sheet_layout(doc, "Other").flags = flags;
    set(&mut doc, 1);
    let scene = compile(&doc, &layout("Other"));
    assert!(close(whole_dash(&scene, line), 1.0), "{}", whole_dash(&scene, line));
    set(&mut doc, 0);
    let scene = compile(&doc, &layout("Other"));
    assert!(close(whole_dash(&scene, line), 0.1), "{}", whole_dash(&scene, line));
}

// --- 4. lineweights ---------------------------------------------------------------

fn weight_of(scene: &Scene, source: Handle) -> (f64, bool) {
    let stroke = scene
        .strokes
        .iter()
        .find(|stroke| stroke.source.selected_by(source))
        .unwrap_or_else(|| panic!("no stroke of {source:?}"));
    (stroke.style.lineweight_mm, stroke.style.cosmetic)
}

#[test]
fn the_default_lineweight_is_what_the_caller_says() {
    use crate::types::LineWeight;
    let mut doc = doc();
    doc.header.lineweight_display = true;
    add_layer(&mut doc, "Thin", Color::Index(3));
    doc.layers.get_mut("Thin").unwrap().line_weight = LineWeight::Default;
    add_layer(&mut doc, "Thick", Color::Index(4));
    doc.layers.get_mut("Thick").unwrap().line_weight = LineWeight::Value(70);
    let mut own = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    own.common.line_weight = LineWeight::Default;
    let own = doc.add_entity(EntityType::Line(own)).unwrap();
    let mut by_layer = Line::from_coords(0.0, 1.0, 0.0, 1.0, 1.0, 0.0);
    by_layer.common.layer = "Thin".to_string();
    let by_layer = doc.add_entity(EntityType::Line(by_layer)).unwrap();
    // A block inside a block; the line at the bottom is ByBlock all the way.
    let block = |doc: &mut CadDocument, name: &str| {
        let mut record = BlockRecord::new(name);
        let handle = doc.allocate_handle();
        record.set_handle(handle);
        doc.block_records.add(record).unwrap();
        handle
    };
    let inner = block(&mut doc, "Inner");
    let mut line = Line::from_coords(0.0, 2.0, 0.0, 1.0, 2.0, 0.0);
    line.common.line_weight = LineWeight::ByBlock;
    line.common.owner_handle = inner;
    doc.add_entity(EntityType::Line(line)).unwrap();
    let outer = block(&mut doc, "Outer");
    let mut nested = Insert::new("Inner", Vector3::ZERO);
    nested.common.line_weight = LineWeight::ByBlock;
    nested.common.owner_handle = outer;
    doc.add_entity(EntityType::Insert(Box::new(nested))).unwrap();
    // ByLayer on a layer of the Default lineweight, and on a 0.70 one.
    let mut thin = Insert::new("Outer", Vector3::ZERO);
    thin.common.layer = "Thin".to_string();
    let thin = doc.add_entity(EntityType::Insert(Box::new(thin))).unwrap();
    let mut thick = Insert::new("Outer", Vector3::new(0.0, 5.0, 0.0));
    thick.common.layer = "Thick".to_string();
    let thick = doc.add_entity(EntityType::Insert(Box::new(thick))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    for source in [own, by_layer, thin] {
        assert_eq!(weight_of(&scene, source), (0.25, false));
    }
    assert_eq!(weight_of(&scene, thick), (0.7, false));
    let options = CompileOptions {
        default_lineweight_mm: 0.5,
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    for source in [own, by_layer, thin] {
        assert_eq!(weight_of(&scene, source), (0.5, false));
    }
    assert_eq!(weight_of(&scene, thick), (0.7, false));
}

fn sheet_layout<'a>(doc: &'a mut CadDocument, name: &str) -> &'a mut crate::objects::Layout {
    doc.objects
        .values_mut()
        .find_map(|object| match object {
            ObjectType::Layout(layout) if layout.name == name => Some(&mut **layout),
            _ => None,
        })
        .unwrap()
}

/// Layout1 as an ISO A4 sheet in millimetres, 1:1.
fn a4(doc: &mut CadDocument) {
    let sheet = sheet_layout(doc, "Layout1");
    sheet.paper_width = 210.0;
    sheet.paper_height = 297.0;
    sheet.plot_paper_units = 1;
    sheet.plot_scale_numerator = 1.0;
    sheet.plot_scale_denominator = 1.0;
}

#[test]
fn sheet_lineweights_are_millimetres_of_the_paper_of_the_layout() {
    let mut doc = doc();
    // An imperial drawing with a metric sheet: one unit of the layout is a
    // millimetre of its paper.
    doc.header.measurement = 0;
    a4(&mut doc);
    doc.add_entity_to_layout(
        EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0)),
        "Layout1",
    )
    .unwrap();
    assert!(close(compile(&doc, &layout("Layout1")).sheet_units_per_mm, 1.0));
    // In inches: 25.4 mm to the unit.
    sheet_layout(&mut doc, "Layout1").plot_paper_units = 0;
    assert!(close(
        compile(&doc, &layout("Layout1")).sheet_units_per_mm,
        1.0 / 25.4
    ));
    // Plotted 1 mm = 2 units, the paper is twice as large in units, and a
    // lineweight with it.
    let sheet = sheet_layout(&mut doc, "Layout1");
    sheet.plot_paper_units = 1;
    sheet.plot_scale_denominator = 2.0;
    assert!(close(compile(&doc, &layout("Layout1")).sheet_units_per_mm, 2.0));
    // "Scale lineweights" plots them scaled like the geometry.
    sheet_layout(&mut doc, "Layout1").plot_flags.scale_lineweights = true;
    assert!(close(compile(&doc, &layout("Layout1")).sheet_units_per_mm, 1.0));
}

#[test]
fn a_plot_preview_shows_the_lineweights_the_layout_plots() {
    use crate::types::LineWeight;
    let mut doc = doc();
    doc.header.lineweight_display = false;
    a4(&mut doc);
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    line.common.line_weight = LineWeight::Value(50);
    let line = doc
        .add_entity_to_layout(EntityType::Line(line), "Layout1")
        .unwrap();
    let mut model = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    model.common.line_weight = LineWeight::Value(35);
    let model = doc.add_entity(EntityType::Line(model)).unwrap();
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(
            Vector3::new(50.0, 50.0, 0.0),
            40.0,
            40.0,
            40.0,
        ))),
        "Layout1",
    )
    .unwrap();
    sheet_layout(&mut doc, "Layout1").plot_flags.print_lineweights = true;
    // On screen LWDISPLAY decides.
    let scene = compile(&doc, &layout("Layout1"));
    assert_eq!(weight_of(&scene, line), (0.0, true));
    let preview = CompileOptions {
        plot_preview: true,
        ..layout("Layout1")
    };
    let scene = compile(&doc, &preview);
    assert_eq!(weight_of(&scene, line), (0.5, false));
    assert_eq!(weight_of(&scene, model), (0.35, false));
    // A layout that plots neither lineweights nor plot styles.
    let flags = &mut sheet_layout(&mut doc, "Layout1").plot_flags;
    flags.print_lineweights = false;
    flags.plot_plot_styles = false;
    doc.header.lineweight_display = true;
    let scene = compile(&doc, &preview);
    assert_eq!(weight_of(&scene, line), (0.0, true));
}

// --- 5. plot styles ------------------------------------------------------------

/// A red line and a true-colour line on Layout1, and a red line in the model
/// seen through a viewport.
fn plot_style_sheet(doc: &mut CadDocument, table: &str) -> (Handle, Handle, Handle) {
    a4(doc);
    let mut red = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
    red.common.color = Color::Index(1);
    let red = doc
        .add_entity_to_layout(EntityType::Line(red), "Layout1")
        .unwrap();
    let mut orange = Line::from_coords(0.0, 1.0, 0.0, 10.0, 1.0, 0.0);
    orange.common.color = Color::Rgb {
        r: 250,
        g: 120,
        b: 0,
    };
    let orange = doc
        .add_entity_to_layout(EntityType::Line(orange), "Layout1")
        .unwrap();
    let mut model = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    model.common.color = Color::Index(1);
    let model = doc.add_entity(EntityType::Line(model)).unwrap();
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(
            Vector3::new(50.0, 50.0, 0.0),
            40.0,
            40.0,
            40.0,
        ))),
        "Layout1",
    )
    .unwrap();
    let sheet = sheet_layout(doc, "Layout1");
    sheet.plot_style_sheet = table.to_string();
    sheet.plot_flags.show_plot_styles = true;
    (red, orange, model)
}

fn paint_of(scene: &Scene, source: Handle) -> ([u8; 3], bool) {
    let stroke = scene
        .strokes
        .iter()
        .find(|stroke| stroke.source.selected_by(source))
        .unwrap_or_else(|| panic!("no stroke of {source:?}"));
    (stroke.style.rgb, stroke.style.aci7)
}

#[test]
fn a_layout_that_displays_plot_styles_is_drawn_through_its_table() {
    let mut doc = doc();
    let (red, orange, model) = plot_style_sheet(&mut doc, "monochrome.ctb");
    let scene = compile(&doc, &layout("Layout1"));
    // Black on the paper: the colour that contrasts with the background.
    assert_eq!(paint_of(&scene, red), ([255, 255, 255], true));
    assert_eq!(paint_of(&scene, model), ([255, 255, 255], true));
    // A true colour is not a colour of the index: no style is its own.
    assert_eq!(paint_of(&scene, orange), ([250, 120, 0], false));
    // Model space has no page setup of the layout.
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(paint_of(&scene, model), ([255, 0, 0], false));
    // Without "Display plot styles" the layout shows the colours.
    sheet_layout(&mut doc, "Layout1").plot_flags.show_plot_styles = false;
    let scene = compile(&doc, &layout("Layout1"));
    assert_eq!(paint_of(&scene, red), ([255, 0, 0], false));
    // A plot preview applies the table the layout plots with.
    sheet_layout(&mut doc, "Layout1").plot_flags.plot_plot_styles = true;
    let preview = CompileOptions {
        plot_preview: true,
        ..layout("Layout1")
    };
    let scene = compile(&doc, &preview);
    assert_eq!(paint_of(&scene, red), ([255, 255, 255], true));
    sheet_layout(&mut doc, "Layout1").plot_flags.plot_plot_styles = false;
    let scene = compile(&doc, &preview);
    assert_eq!(paint_of(&scene, red), ([255, 0, 0], false));
}

#[test]
fn a_table_of_the_caller_gives_colour_screening_and_lineweight() {
    use crate::render::plot_style::tests::{ctb_text, table_file};
    let mut doc = doc();
    doc.header.lineweight_display = true;
    let (red, orange, model) = plot_style_sheet(&mut doc, "C:\\Styles\\Office.ctb");
    // Colour 1: blue ink, half of it, 0.7 mm wide.
    let word = i64::from(0xC2_00_00_FF_u32 as i32);
    let file = table_file("CTBVER1", &ctb_text(1, word, 50, 4));
    let options = CompileOptions {
        plot_style_tables: vec![("office.CTB".to_string(), file.into())],
        ..layout("Layout1")
    };
    let scene = compile(&doc, &options);
    for source in [red, model] {
        assert_eq!(paint_of(&scene, source), ([128, 128, 255], false));
        assert_eq!(weight_of(&scene, source), (0.7, false));
    }
    assert_eq!(paint_of(&scene, orange), ([250, 120, 0], false));
    assert!(scene.skipped.iter().all(|entry| entry.kind != "PlotStyleTable"));
}

#[test]
fn a_table_that_is_not_found_changes_nothing_and_is_reported() {
    let mut doc = doc();
    let (red, _orange, _model) = plot_style_sheet(&mut doc, "nowhere.ctb");
    let scene = compile(&doc, &layout("Layout1"));
    assert_eq!(paint_of(&scene, red), ([255, 0, 0], false));
    let reported: Vec<_> = scene
        .skipped
        .iter()
        .filter(|entry| entry.kind == "PlotStyleTable")
        .collect();
    assert_eq!(reported.len(), 1);
    assert!(reported[0].reason.contains("nowhere.ctb"), "{}", reported[0].reason);
}

/// A named plot style of the drawing: a placeholder object under `name` in
/// the plot style dictionary.
fn add_plot_style(doc: &mut CadDocument, name: &str) -> Handle {
    let handle = doc.allocate_handle();
    let dictionary = doc.header.acad_plotstylename_dict_handle;
    let mut placeholder = crate::objects::PlaceHolder::new();
    placeholder.handle = handle;
    placeholder.owner = dictionary;
    doc.objects.insert(handle, ObjectType::PlaceHolder(placeholder));
    let Some(ObjectType::DictionaryWithDefault(names)) = doc.objects.get_mut(&dictionary) else {
        panic!("a new drawing has its plot style dictionary");
    };
    names.entries.push((name.to_string(), handle));
    handle
}

/// A drawing with named plot styles whose Layout1 displays them through
/// `office.stb`, and the options that hold that table: `Blue` plots blue
/// ink 0.7 mm wide, `Faint` a quarter of the ink of the object.
fn named_plot_styles(doc: &mut CadDocument) -> (Handle, Handle, CompileOptions) {
    use crate::render::plot_style::tests::{stb_text, table_file};
    a4(doc);
    doc.header.plotstyle_mode = false;
    doc.header.lineweight_display = true;
    let blue = add_plot_style(doc, "Blue");
    let faint = add_plot_style(doc, "Faint");
    let sheet = sheet_layout(doc, "Layout1");
    sheet.plot_style_sheet = "office.stb".to_string();
    sheet.plot_flags.show_plot_styles = true;
    let word = i64::from(0xC2_00_00_FF_u32 as i32);
    let text = stb_text(&[("Blue", word, 13, 100, 3), ("Faint", -1, 13, 25, 0)]);
    let options = CompileOptions {
        plot_style_tables: vec![("Office.STB".to_string(), table_file("STBVER1", &text).into())],
        ..layout("Layout1")
    };
    (blue, faint, options)
}

/// A red line on Layout1 at height `y`, as `edit` leaves it.
fn sheet_line(doc: &mut CadDocument, y: f64, edit: impl FnOnce(&mut Line)) -> Handle {
    let mut line = Line::from_coords(0.0, y, 0.0, 10.0, y, 0.0);
    line.common.color = Color::Index(1);
    edit(&mut line);
    doc.add_entity_to_layout(EntityType::Line(line), "Layout1")
        .unwrap()
}

#[test]
fn a_named_table_gives_each_object_the_style_it_names() {
    let mut doc = doc();
    let (blue, faint, options) = named_plot_styles(&mut doc);
    add_layer(&mut doc, "Pipes", Color::Index(3));
    doc.layers.get_mut("Pipes").unwrap().plotstyle_handle = blue;
    // The style the entity names.
    let own = sheet_line(&mut doc, 0.0, |line| {
        line.common.plotstyle_flags = 3;
        line.common.plotstyle_handle = Some(faint);
    });
    // ByLayer: the style of the layer, whatever the colour of the entity.
    let by_layer = sheet_line(&mut doc, 1.0, |line| line.common.layer = "Pipes".to_string());
    // A true colour has a named style like any other colour.
    let orange = sheet_line(&mut doc, 2.0, |line| {
        line.common.layer = "Pipes".to_string();
        line.common.color = Color::Rgb { r: 250, g: 120, b: 0 };
    });
    // Layer 0 has the default style, Normal, and so has ByBlock outside an
    // insert: nothing changes.
    let normal = sheet_line(&mut doc, 3.0, |_| {});
    let by_block = sheet_line(&mut doc, 4.0, |line| line.common.plotstyle_flags = 1);
    // Model space seen through a viewport is plotted by the same table.
    let mut model = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    model.common.layer = "Pipes".to_string();
    let model = doc.add_entity(EntityType::Line(model)).unwrap();
    doc.add_entity_to_layout(
        EntityType::Viewport(Box::new(model_window(Vector3::new(50.0, 50.0, 0.0), 40.0, 40.0, 40.0))),
        "Layout1",
    )
    .unwrap();

    let scene = compile(&doc, &options);
    assert!(scene.skipped.iter().all(|entry| entry.kind != "PlotStyleTable"));
    // A quarter of red ink on white paper.
    assert_eq!(paint_of(&scene, own), ([255, 191, 191], false));
    for source in [by_layer, orange, model] {
        assert_eq!(paint_of(&scene, source), ([0, 0, 255], false));
        assert_eq!(weight_of(&scene, source), (0.7, false));
    }
    for source in [normal, by_block] {
        assert_eq!(paint_of(&scene, source), ([255, 0, 0], false));
    }
    // Without "Display plot styles" the layout shows the colours, and model
    // space has no page setup.
    sheet_layout(&mut doc, "Layout1").plot_flags.show_plot_styles = false;
    let scene = compile(&doc, &options);
    assert_eq!(paint_of(&scene, by_layer), ([255, 0, 0], false));
    // A plot preview goes by what the layout plots with.
    let preview = CompileOptions {
        plot_preview: true,
        ..options.clone()
    };
    sheet_layout(&mut doc, "Layout1").plot_flags.plot_plot_styles = true;
    assert_eq!(paint_of(&compile(&doc, &preview), by_layer), ([0, 0, 255], false));
    sheet_layout(&mut doc, "Layout1").plot_flags.plot_plot_styles = false;
    assert_eq!(paint_of(&compile(&doc, &preview), by_layer), ([255, 0, 0], false));
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(paint_of(&scene, model), ([0, 255, 0], false));
}

#[test]
fn a_named_style_is_inherited_through_an_insert() {
    let mut doc = doc();
    let (blue, faint, options) = named_plot_styles(&mut doc);
    add_layer(&mut doc, "Pipes", Color::Index(3));
    doc.layers.get_mut("Pipes").unwrap().plotstyle_handle = blue;
    // A block of one red line, as `edit` leaves it, inserted on Layout1 as
    // `place` leaves the insert.
    let part = |doc: &mut CadDocument, name: &str, edit: &dyn Fn(&mut Line), place: &dyn Fn(&mut Insert)| {
        let mut record = BlockRecord::new(name);
        let block = doc.allocate_handle();
        record.set_handle(block);
        doc.block_records.add(record).unwrap();
        let mut line = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        line.common.color = Color::Index(1);
        line.common.owner_handle = block;
        edit(&mut line);
        doc.add_entity(EntityType::Line(line)).unwrap();
        let mut insert = Insert::new(name, Vector3::new(20.0, 20.0, 0.0));
        place(&mut insert);
        doc.add_entity_to_layout(EntityType::Insert(Box::new(insert)), "Layout1")
            .unwrap()
    };
    let by_block = |line: &mut Line| line.common.plotstyle_flags = 1;
    let named = |insert: &mut Insert| {
        insert.common.plotstyle_flags = 3;
        insert.common.plotstyle_handle = Some(faint);
    };
    let on_pipes = |insert: &mut Insert| insert.common.layer = "Pipes".to_string();
    // ByBlock content takes the style the insert names, or has by its layer.
    let from_insert = part(&mut doc, "A", &by_block, &named);
    let from_layer_of_insert = part(&mut doc, "B", &by_block, &on_pipes);
    // ByLayer content on layer 0 is on the layer of the insert.
    let layer_zero = part(&mut doc, "C", &|_| {}, &on_pipes);
    // Content with a style of its own, or on a layer of its own, keeps it.
    let own = part(
        &mut doc,
        "D",
        &|line| {
            line.common.plotstyle_flags = 3;
            line.common.plotstyle_handle = Some(blue);
        },
        &named,
    );
    let own_layer = part(&mut doc, "E", &|line| line.common.layer = "Pipes".to_string(), &named);
    // An insert that is ByBlock itself, outside any insert, has Normal.
    let normal = part(&mut doc, "F", &by_block, &|insert| insert.common.plotstyle_flags = 1);
    // Inside another insert it passes on what that one has: block G holds a
    // ByBlock insert of A, whose line is ByBlock too.
    let mut record = BlockRecord::new("G");
    let outer = doc.allocate_handle();
    record.set_handle(outer);
    doc.block_records.add(record).unwrap();
    let mut inner = Insert::new("A", Vector3::ZERO);
    inner.common.plotstyle_flags = 1;
    inner.common.owner_handle = outer;
    doc.add_entity(EntityType::Insert(Box::new(inner))).unwrap();
    let mut nested = Insert::new("G", Vector3::new(40.0, 20.0, 0.0));
    nested.common.layer = "Pipes".to_string();
    let nested = doc
        .add_entity_to_layout(EntityType::Insert(Box::new(nested)), "Layout1")
        .unwrap();

    let scene = compile(&doc, &options);
    assert_eq!(paint_of(&scene, nested), ([0, 0, 255], false));
    assert_eq!(paint_of(&scene, from_insert), ([255, 191, 191], false));
    for source in [from_layer_of_insert, layer_zero, own, own_layer] {
        assert_eq!(paint_of(&scene, source), ([0, 0, 255], false), "{source:?}");
    }
    assert_eq!(paint_of(&scene, normal), ([255, 0, 0], false));
}

#[test]
fn a_named_table_needs_a_drawing_with_named_plot_styles() {
    let mut doc = doc();
    let (blue, _faint, options) = named_plot_styles(&mut doc);
    let line = sheet_line(&mut doc, 0.0, |line| {
        line.common.plotstyle_flags = 3;
        line.common.plotstyle_handle = Some(blue);
    });
    // A style the table does not hold, and a handle that names no style,
    // change nothing.
    let other = add_plot_style(&mut doc, "Elsewhere");
    let unknown = sheet_line(&mut doc, 1.0, |line| {
        line.common.plotstyle_flags = 3;
        line.common.plotstyle_handle = Some(other);
    });
    let dangling = sheet_line(&mut doc, 2.0, |line| {
        line.common.plotstyle_flags = 3;
        line.common.plotstyle_handle = Some(Handle::new(0xFFFF_FFF0));
    });
    // A layer that has its style by name only.
    add_layer(&mut doc, "Named", Color::Index(3));
    doc.layers.get_mut("Named").unwrap().plot_style = "blue".to_string();
    let by_name = sheet_line(&mut doc, 3.0, |line| line.common.layer = "Named".to_string());
    // "Dictionary default" (flags 2) is not ByLayer: the layer's style is
    // not taken.
    let by_default = sheet_line(&mut doc, 4.0, |line| {
        line.common.layer = "Named".to_string();
        line.common.plotstyle_flags = 2;
    });
    let scene = compile(&doc, &options);
    assert_eq!(paint_of(&scene, line), ([0, 0, 255], false));
    assert_eq!(paint_of(&scene, by_name), ([0, 0, 255], false));
    for source in [unknown, dangling, by_default] {
        assert_eq!(paint_of(&scene, source), ([255, 0, 0], false));
    }
    // The default of the dictionary need not be Normal.
    let dictionary = doc.header.acad_plotstylename_dict_handle;
    let Some(ObjectType::DictionaryWithDefault(names)) = doc.objects.get_mut(&dictionary) else {
        panic!("a new drawing has its plot style dictionary");
    };
    let normal = std::mem::replace(&mut names.default_handle, blue);
    assert_eq!(paint_of(&compile(&doc, &options), by_default), ([0, 0, 255], false));
    let Some(ObjectType::DictionaryWithDefault(names)) = doc.objects.get_mut(&dictionary) else {
        panic!("a new drawing has its plot style dictionary");
    };
    names.default_handle = normal;
    // A drawing with colour-dependent plot styles names no styles: the
    // table is not applied, and the scene says so.
    doc.header.plotstyle_mode = true;
    let scene = compile(&doc, &options);
    assert_eq!(paint_of(&scene, line), ([255, 0, 0], false));
    let reported: Vec<_> = scene
        .skipped
        .iter()
        .filter(|entry| entry.kind == "PlotStyleTable")
        .collect();
    assert_eq!(reported.len(), 1);
    assert!(reported[0].reason.contains("office.stb"), "{}", reported[0].reason);
    assert!(reported[0].reason.contains("colour-dependent"), "{}", reported[0].reason);
}

#[test]
fn a_named_style_reaches_into_an_external_reference_by_name() {
    // The referenced drawing: a line on layer 0, a line on a layer with a
    // style of that drawing, and a line on a layer the host gives a style.
    let mut xref = doc();
    xref.header.plotstyle_mode = false;
    let faint = add_plot_style(&mut xref, "Faint");
    add_layer(&mut xref, "Own", Color::Index(1));
    xref.layers.get_mut("Own").unwrap().plotstyle_handle = faint;
    add_layer(&mut xref, "Retained", Color::Index(1));
    for (y, layer) in [(0.0, "0"), (1.0, "Own"), (2.0, "Retained")] {
        let mut line = Line::from_coords(0.0, y, 0.0, 1.0, y, 0.0);
        line.common.color = Color::Index(1);
        line.common.layer = layer.to_string();
        xref.add_entity(EntityType::Line(line)).unwrap();
    }
    let file = crate::DxfWriter::new(&xref).write_to_vec().unwrap();

    let mut doc = doc();
    let (blue, _faint, mut options) = named_plot_styles(&mut doc);
    options.xref_files.push(("part.dxf".to_string(), file));
    // Handles of two drawings overlap: the host's Blue has the handle the
    // xref's Faint has, and must not be taken for it.
    assert_eq!(blue, faint);
    add_layer(&mut doc, "Pipes", Color::Index(3));
    doc.layers.get_mut("Pipes").unwrap().plotstyle_handle = blue;
    let mut retained = crate::tables::Layer::new("REF|Retained");
    retained.color = Color::Index(1);
    retained.flags.xref_dependent = true;
    retained.plotstyle_handle = blue;
    doc.layers.add(retained).unwrap();
    doc.header.retain_xref_visibility = true;
    let mut record = BlockRecord::new("REF");
    record.xref_path = "part.dxf".to_string();
    record.flags.is_xref = true;
    doc.block_records.add(record).unwrap();
    let mut insert = Insert::new("REF", Vector3::new(20.0, 20.0, 0.0));
    insert.common.layer = "Pipes".to_string();
    doc.add_entity_to_layout(EntityType::Insert(Box::new(insert)), "Layout1")
        .unwrap();

    let scene = compile(&doc, &options);
    assert!(scene.skipped.is_empty(), "{:?}", scene.skipped);
    let paint_at = |y: f64| {
        let stroke = scene
            .strokes
            .iter()
            .find(|stroke| (stroke.points[0].y - (20.0 + y)).abs() < 1e-9)
            .unwrap_or_else(|| panic!("no stroke at {y}"));
        stroke.style.rgb
    };
    // Layer 0 content is on the layer of the insert, a layer of the host.
    assert_eq!(paint_at(0.0), [0, 0, 255]);
    // A layer of the xref keeps the style the xref gives it.
    assert_eq!(paint_at(1.0), [255, 191, 191]);
    // With VISRETAIN the host's row of an xref layer gives the style.
    assert_eq!(paint_at(2.0), [0, 0, 255]);
}

// --- 6. the geographic marker ------------------------------------------------------

fn add_geodata(doc: &mut CadDocument, design_point: Vector3) -> Handle {
    let mut geodata = crate::objects::GeoData::new();
    geodata.handle = doc.allocate_handle();
    geodata.design_point = design_point;
    let handle = geodata.handle;
    doc.objects
        .insert(handle, ObjectType::GeoData(Box::new(geodata)));
    handle
}

fn marker_extent(scene: &Scene, geodata: Handle) -> Option<[f64; 4]> {
    let mut extent = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut any = false;
    for stroke in &scene.strokes {
        if stroke.source.handle != geodata {
            continue;
        }
        for point in &stroke.points {
            any = true;
            extent = [
                extent[0].min(point.x),
                extent[1].min(point.y),
                extent[2].max(point.x),
                extent[3].max(point.y),
            ];
        }
    }
    any.then_some(extent)
}

fn square(doc: &mut CadDocument, side: f64) {
    for (a, b) in [
        ((0.0, 0.0), (side, 0.0)),
        ((side, 0.0), (side, side)),
        ((side, side), (0.0, side)),
        ((0.0, side), (0.0, 0.0)),
    ] {
        doc.add_entity(EntityType::Line(Line::from_coords(
            a.0, a.1, 0.0, b.0, b.1, 0.0,
        )))
        .unwrap();
    }
}

#[test]
fn the_geographic_marker_stands_on_the_design_point() {
    let mut doc = doc();
    square(&mut doc, 100.0);
    let geodata = add_geodata(&mut doc, Vector3::new(40.0, 60.0, 0.0));
    let scene = compile(&doc, &CompileOptions::default());
    let extent = marker_extent(&scene, geodata).expect("no marker");
    // A pin 5 % of the drawing high, its tip on the point.
    assert!(close(extent[1], 60.0) && close(extent[3], 65.0), "{extent:?}");
    assert!(close((extent[0] + extent[2]) / 2.0, 40.0), "{extent:?}");
    assert!(extent[2] - extent[0] < 5.0);
    // It does not move the extents of the drawing.
    let (min, max) = scene.bounds_min_max().unwrap();
    assert_eq!((min.x, min.y, max.x, max.y), (0.0, 0.0, 100.0, 100.0));
    // The caller, or the drawing, may turn it off.
    let options = CompileOptions {
        geo_marker: false,
        ..CompileOptions::default()
    };
    assert!(marker_extent(&compile(&doc, &options), geodata).is_none());
    assert!(doc.set_drawing_variable("GEOMARKERVISIBILITY", "0"));
    assert!(marker_extent(&compile(&doc, &CompileOptions::default()), geodata).is_none());
    // A layout shows none on its sheet.
    assert!(doc.set_drawing_variable("GEOMARKERVISIBILITY", "1"));
    let options = CompileOptions {
        unopened_layout_viewport: false,
        ..layout("Layout1")
    };
    assert!(marker_extent(&compile(&doc, &options), geodata).is_none());
}

#[test]
fn the_geographic_marker_of_an_empty_drawing_is_all_there_is() {
    let mut doc = doc();
    let geodata = add_geodata(&mut doc, Vector3::new(7.0, 8.0, 0.0));
    let scene = compile(&doc, &CompileOptions::default());
    let extent = marker_extent(&scene, geodata).expect("no marker");
    assert!(close(extent[1], 8.0) && extent[3] > 8.0, "{extent:?}");
    assert!(close((extent[0] + extent[2]) / 2.0, 7.0));
}

#[test]
fn a_geographic_marker_far_from_the_drawing_is_left_out() {
    let mut doc = doc();
    square(&mut doc, 100.0);
    let geodata = add_geodata(&mut doc, Vector3::new(1.0e6, 2.0e6, 0.0));
    let scene = compile(&doc, &CompileOptions::default());
    assert!(marker_extent(&scene, geodata).is_none());
    let (_, max) = scene.bounds_min_max().unwrap();
    assert_eq!((max.x, max.y), (100.0, 100.0));
    assert!(scene
        .skipped
        .iter()
        .any(|entry| entry.kind == "GeoData" && entry.source.handle == geodata));
}
