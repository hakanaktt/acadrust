//! Layout viewports: the sign of the twist, and model documentation
//! (drawing views).
//!
//! - A viewport twisted by `-a` shows a model line drawn at angle `a`
//!   horizontally: that is how a sheet is turned to read a rotated street
//!   plan, and how the drawing's own texts end up horizontal on paper.
//! - The viewport of a drawing view is flagged invisible: its frame is hidden
//!   (the view border draws it), its view is still shown.
//! - Each drawing view has a second viewport with its rectangle, the template
//!   looking at the source model from above; AutoCAD draws only the active
//!   viewport the border names.
//! - The projected geometry of a drawing view is an insert in model space
//!   naming its viewport (`view_rep_handle`): it shows through that viewport
//!   only, never in model space nor through another viewport.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Insert, Line, ViewBorder, Viewport};
use acadrust::render::{compile, CompileOptions, DisplaySpace, Scene};
use acadrust::types::{Handle, Vector3};
use acadrust::{BlockRecord, CadDocument};

fn viewport(center: (f64, f64), size: f64, target: (f64, f64)) -> Viewport {
    let mut v = Viewport::new();
    v.id = 2;
    v.center = Vector3::new(center.0, center.1, 0.0);
    v.width = size;
    v.height = size;
    v.view_center = Vector3::ZERO;
    v.view_target = Vector3::new(target.0, target.1, 0.0);
    v.view_height = size;
    v.view_direction = Vector3::new(0.0, 0.0, 1.0);
    v.status.is_on = true;
    v
}

fn line(doc: &mut CadDocument, a: (f64, f64), b: (f64, f64)) -> Handle {
    doc.add_entity(EntityType::Line(Line::from_coords(a.0, a.1, 0.0, b.0, b.1, 0.0))).unwrap()
}

fn sheet(doc: &CadDocument) -> Scene {
    compile(doc, &CompileOptions { space: DisplaySpace::Layout("Layout1".into()), ..Default::default() })
}

fn strokes_of(scene: &Scene, handle: Handle) -> Vec<&acadrust::render::Stroke> {
    scene.strokes.iter().filter(|s| s.source.selection_handle() == handle).collect()
}

#[test]
fn a_viewport_twisted_by_minus_a_shows_a_line_at_angle_a_horizontally() {
    let mut doc = CadDocument::new();
    let a = 30f64.to_radians();
    let handle = line(&mut doc, (0.0, 0.0), (4.0 * a.cos(), 4.0 * a.sin()));
    let mut v = viewport((50.0, 50.0), 40.0, (0.0, 0.0));
    v.twist_angle = -a;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(v)), "Layout1").unwrap();
    let scene = sheet(&doc);
    let strokes = strokes_of(&scene, handle);
    assert_eq!(strokes.len(), 1);
    let (p, q) = (strokes[0].points[0], strokes[0].points[1]);
    assert!((q.y - p.y).abs() < 1e-9, "not horizontal: {p:?} -> {q:?}");
    assert!((q.x - p.x - 4.0).abs() < 1e-9, "{p:?} -> {q:?}");
}

#[test]
fn an_invisible_viewport_shows_its_view_without_its_frame() {
    let mut doc = CadDocument::new();
    let handle = line(&mut doc, (-1.0, 0.0), (1.0, 0.0));
    let mut v = viewport((50.0, 50.0), 20.0, (0.0, 0.0));
    v.common.invisible = true;
    let vh = doc.add_entity_to_layout(EntityType::Viewport(Box::new(v)), "Layout1").unwrap();
    let scene = sheet(&doc);
    assert_eq!(strokes_of(&scene, handle).len(), 1, "the view is shown");
    assert!(strokes_of(&scene, vh).is_empty(), "the frame is hidden");
}

/// A drawing view on `Layout1`: a model line under the template viewport
/// (looking at the origin), a projected line under the active one (looking
/// at x = 100), both viewports in the rectangle of the view border.
fn drawing_view(view_rep: bool) -> (CadDocument, Handle, Handle, Handle) {
    let mut doc = CadDocument::new();
    let source = line(&mut doc, (-1.0, 0.0), (1.0, 0.0));
    let template = viewport((50.0, 50.0), 20.0, (0.0, 0.0));
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(template)), "Layout1").unwrap();
    let active = viewport((50.0, 50.0), 20.0, (100.0, 0.0));
    let active = doc.add_entity_to_layout(EntityType::Viewport(Box::new(active)), "Layout1").unwrap();
    let mut border = ViewBorder::new();
    border.min = [40.0, 40.0];
    border.max = [60.0, 60.0];
    border.center = [50.0, 50.0];
    border.active_viewport = active;
    doc.add_entity_to_layout(EntityType::ViewBorder(Box::new(border)), "Layout1").unwrap();

    doc.block_records.add(BlockRecord::new("VIEW")).unwrap();
    let projected = line(&mut doc, (99.0, 0.0), (101.0, 0.0));
    if let Some(ms) = doc.block_records.get_mut("*Model_Space") {
        ms.entity_handles.retain(|&h| h != projected);
    }
    doc.block_records.get_mut("VIEW").unwrap().entity_handles.push(projected);
    let mut insert = Insert::new("VIEW".to_string(), Vector3::ZERO);
    if view_rep {
        insert.view_rep_handle = Some(active);
    }
    let insert = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    (doc, source, insert, active)
}

#[test]
fn the_template_viewport_of_a_drawing_view_draws_nothing() {
    let (doc, source, insert, _) = drawing_view(true);
    let scene = sheet(&doc);
    assert!(strokes_of(&scene, source).is_empty(), "the template showed the source model");
    assert_eq!(strokes_of(&scene, insert).len(), 1, "the active viewport shows the view");
}

#[test]
fn a_drawing_view_is_hidden_from_model_space() {
    let (doc, source, insert, _) = drawing_view(true);
    let scene = compile(&doc, &CompileOptions::default());
    assert_eq!(strokes_of(&scene, source).len(), 1);
    assert!(strokes_of(&scene, insert).is_empty(), "the drawing view showed in model space");
    assert!(scene.skipped.iter().any(|s| s.source.handle == insert));
}

#[test]
fn a_drawing_view_shows_only_through_its_viewport() {
    let (mut doc, _, insert, _) = drawing_view(true);
    // A second, ordinary viewport elsewhere on the sheet, looking at the view.
    let other = viewport((150.0, 50.0), 20.0, (100.0, 0.0));
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(other)), "Layout1").unwrap();
    let scene = sheet(&doc);
    let strokes = strokes_of(&scene, insert);
    assert_eq!(strokes.len(), 1, "{strokes:?}");
    assert!(strokes[0].points.iter().all(|p| p.x < 100.0), "drawn through the other viewport");
}

#[test]
fn an_ordinary_insert_shows_through_every_viewport() {
    let (mut doc, _, insert, _) = drawing_view(false);
    let other = viewport((150.0, 50.0), 20.0, (100.0, 0.0));
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(other)), "Layout1").unwrap();
    let scene = sheet(&doc);
    assert_eq!(strokes_of(&scene, insert).len(), 2);
}
