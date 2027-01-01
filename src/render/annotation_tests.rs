//! Annotative objects on a sheet: each viewport draws the representation
//! stored for its own annotation scale, and leaves out an object that has none.
//!
//! Model units are metres and paper units millimetres, so 1:500 is the scale
//! 1 : 0.5 and 1:2000 is 1 : 2. A viewport here shows the model 1 : 1 whatever
//! its annotation scale, so sheet coordinates are model coordinates.

use crate::document::CadDocument;
use crate::entities::multileader::{LeaderLine, LeaderRoot};
use crate::entities::{
    BoundaryEdge, BoundaryPath, DimensionLinear, EntityType, Hatch, HatchPatternLine, Leader, Line,
    MText, MultiLeader, PolylineEdge, Text, Tolerance, Viewport,
};
use crate::objects::{
    DimContext, DimSubtype, HatchScaleContext, LeaderContext, MTextContext, ObjectContextData,
    ObjectContextKind,
};
use crate::objects::{Dictionary, ObjectType, Scale};
use crate::tables::{BlockRecord, DimStyle, TableEntry};
use crate::types::{Handle, Vector2, Vector3};
use crate::xdata::{ExtendedDataRecord, XDataValue};

use super::{compile, CompileOptions, DisplaySpace, Scene};

struct Sheet {
    doc: CadDocument,
    s500: Handle,
    s1000: Handle,
    s2000: Handle,
    viewport: Handle,
}

fn scale(doc: &mut CadDocument, name: &str, drawing_units: f64) -> Handle {
    let handle = doc.allocate_handle();
    let mut scale = Scale::new(name, 1.0, drawing_units);
    scale.handle = handle;
    doc.objects.insert(handle, ObjectType::Scale(scale));
    handle
}

fn sheet() -> Sheet {
    let mut doc = CadDocument::new();
    let s500 = scale(&mut doc, "1:500", 0.5);
    let s1000 = scale(&mut doc, "1:1000", 1.0);
    let s2000 = scale(&mut doc, "1:2000", 2.0);
    let mut viewport = Viewport::new();
    viewport.id = 2;
    viewport.width = 2000.0;
    viewport.height = 2000.0;
    viewport.view_height = 2000.0;
    viewport.view_direction = Vector3::UNIT_Z;
    let viewport = doc
        .add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
        .unwrap();
    Sheet { doc, s500, s1000, s2000, viewport }
}

impl Sheet {
    fn show_all(&mut self, visible: bool) {
        let layout = self
            .doc
            .objects
            .values()
            .find_map(|o| match o {
                ObjectType::Layout(l) if l.name == "Layout1" => Some(l.handle),
                _ => None,
            })
            .unwrap();
        let mut flag = ExtendedDataRecord::new("AcadAnnoAV");
        flag.add_value(XDataValue::Integer16(i16::from(visible)));
        self.doc.set_object_xdata_record(layout, flag);
    }

    fn show_at(&mut self, scale: Handle) -> Scene {
        self.doc.set_viewport_annotation_scale(self.viewport, scale);
        let options = CompileOptions {
            space: DisplaySpace::Layout("Layout1".to_string()),
            ..CompileOptions::default()
        };
        compile(&self.doc, &options)
    }

    /// Adds `entity` as an annotative object. The first representation is the
    /// default one, the one the entity's own fields hold.
    fn annotative(&mut self, mut entity: EntityType, representations: Vec<(Handle, ObjectContextKind)>) -> Handle {
        let mut flag = ExtendedDataRecord::new("AcadAnnotative");
        flag.add_value(XDataValue::String("AnnotativeData".to_string()));
        flag.add_value(XDataValue::ControlString("{".to_string()));
        flag.add_value(XDataValue::Integer16(1));
        flag.add_value(XDataValue::Integer16(1));
        flag.add_value(XDataValue::ControlString("}".to_string()));
        entity.common_mut().extended_data.add_record(flag);
        let owner = self.doc.add_entity(entity).unwrap();
        let outer = self.doc.ensure_extension_dictionary(owner);
        let manager = self.doc.allocate_handle();
        let list = self.doc.allocate_handle();
        let mut scales = Dictionary::new();
        scales.handle = list;
        scales.owner = manager;
        for (index, (scale, kind)) in representations.into_iter().enumerate() {
            let handle = self.doc.allocate_handle();
            scales.add_entry(format!("*A{}", index + 1), handle);
            self.doc.objects.insert(
                handle,
                ObjectType::ObjectContextData(Box::new(ObjectContextData {
                    handle,
                    owner_handle: list,
                    reactors: Vec::new(),
                    xdictionary_handle: None,
                    class_version: 4,
                    has_file_to_extension_dictionary: true,
                    uses_legacy_mleader_context_base: false,
                    is_default: index == 0,
                    scale,
                    kind,
                })),
            );
        }
        self.doc.objects.insert(list, ObjectType::Dictionary(scales));
        let mut middle = Dictionary::new();
        middle.handle = manager;
        middle.owner = outer;
        middle.add_entry("ACDB_ANNOTATIONSCALES", list);
        self.doc.objects.insert(manager, ObjectType::Dictionary(middle));
        let Some(ObjectType::Dictionary(outer)) = self.doc.objects.get_mut(&outer) else {
            panic!("extension dictionary");
        };
        outer.add_entry("AcDbContextDataManager", manager);
        owner
    }
}

/// Every stroke, fill and glyph anchor drawn for `owner`.
fn points(scene: &Scene, owner: Handle) -> Vec<Vector3> {
    let ours = |source: &super::scene::EntityRef| source.handle == owner || source.insert_path.contains(&owner);
    let mut out: Vec<Vector3> = Vec::new();
    for stroke in scene.strokes.iter().filter(|s| ours(&s.source)) {
        out.extend(stroke.points.iter().copied());
    }
    for fill in scene.fills.iter().filter(|f| ours(&f.source)) {
        out.extend(fill.triangles.iter().copied());
    }
    for glyph in scene.glyphs.iter().filter(|g| ours(&g.source)) {
        out.push(glyph.anchor);
    }
    out
}

/// Low and high corner of what was drawn for `owner`.
fn extent(scene: &Scene, owner: Handle) -> (Vector2, Vector2) {
    let points = points(scene, owner);
    assert!(!points.is_empty(), "nothing was drawn");
    let mut low = Vector2::new(f64::INFINITY, f64::INFINITY);
    let mut high = Vector2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in points {
        low = Vector2::new(low.x.min(p.x), low.y.min(p.y));
        high = Vector2::new(high.x.max(p.x), high.y.max(p.y));
    }
    (low, high)
}

fn text_kind(x: f64, y: f64, rotation: f64) -> ObjectContextKind {
    ObjectContextKind::Text {
        horizontal_mode: 0,
        rotation,
        insertion: Vector2::new(x, y),
        alignment: Vector2::new(0.0, 0.0),
    }
}

fn text(x: f64, y: f64) -> EntityType {
    let mut text = Text::with_value("HHHH", Vector3::new(x, y, 0.0));
    text.height = 2.0;
    EntityType::Text(Box::new(text))
}

#[test]
fn text_is_drawn_at_the_viewports_scale() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let owner = sheet.annotative(text(100.0, 100.0), vec![(s500, text_kind(100.0, 100.0, 0.0)), (s2000, text_kind(300.0, 200.0, 0.0))]);
    let near = extent(&sheet.show_at(s500), owner);
    assert!((near.0.x - 100.0).abs() < 1.0 && (near.0.y - 100.0).abs() < 0.5, "{near:?}");
    assert!((near.1.y - near.0.y - 2.0).abs() < 0.5, "{near:?}");
    let far = extent(&sheet.show_at(s2000), owner);
    assert!((far.0.x - 300.0).abs() < 4.0 && (far.0.y - 200.0).abs() < 2.0, "{far:?}");
    assert!((far.1.y - far.0.y - 8.0).abs() < 2.0, "four times as tall: {far:?}");
}

#[test]
fn text_takes_the_rotation_of_its_representation() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let owner = sheet.annotative(
        text(100.0, 100.0),
        vec![(s500, text_kind(100.0, 100.0, 0.0)), (s2000, text_kind(100.0, 100.0, std::f64::consts::FRAC_PI_2))],
    );
    let (low, high) = extent(&sheet.show_at(s2000), owner);
    assert!(high.y - low.y > 2.0 * (high.x - low.x), "upright: {low:?} {high:?}");
}

#[test]
fn centred_text_is_centred_on_its_representations_alignment_point() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let mut centred = Text::with_value("HHHH", Vector3::new(96.0, 100.0, 0.0));
    centred.height = 2.0;
    centred.horizontal_alignment = crate::entities::TextHorizontalAlignment::Center;
    centred.alignment_point = Some(Vector3::new(100.0, 100.0, 0.0));
    let at = |x: f64, y: f64| ObjectContextKind::Text {
        horizontal_mode: 1,
        rotation: 0.0,
        // BricsCAD does not keep a usable insertion point for aligned text.
        insertion: Vector2::new(-0.4, y),
        alignment: Vector2::new(x, y),
    };
    let owner = sheet.annotative(EntityType::Text(Box::new(centred)), vec![(s500, at(100.0, 100.0)), (s2000, at(400.0, 300.0))]);
    let (low, high) = extent(&sheet.show_at(s2000), owner);
    assert!(((low.x + high.x) * 0.5 - 400.0).abs() < 4.0, "{low:?} {high:?}");
    assert!((low.y - 300.0).abs() < 2.0, "{low:?} {high:?}");
}

#[test]
fn an_object_without_the_viewports_scale_is_left_out() {
    let mut sheet = sheet();
    sheet.show_all(false);
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let owner = sheet.annotative(text(100.0, 100.0), vec![(s500, text_kind(100.0, 100.0, 0.0))]);
    assert!(!points(&sheet.show_at(s500), owner).is_empty());
    assert!(points(&sheet.show_at(s2000), owner).is_empty());
}

#[test]
fn a_layout_showing_all_annotative_objects_draws_the_default_representation() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let owner = sheet.annotative(text(100.0, 100.0), vec![(s500, text_kind(100.0, 100.0, 0.0))]);
    sheet.show_all(true);
    let (low, high) = extent(&sheet.show_at(s2000), owner);
    assert!((high.y - low.y - 2.0).abs() < 0.5, "as stored: {low:?} {high:?}");
}

#[test]
fn a_scale_matches_by_name_and_ratio_not_by_handle() {
    let mut sheet = sheet();
    sheet.show_all(false);
    let s500 = sheet.s500;
    let owner = sheet.annotative(text(100.0, 100.0), vec![(s500, text_kind(100.0, 100.0, 0.0))]);
    let same = scale(&mut sheet.doc, "1:500", 0.5);
    assert!(!points(&sheet.show_at(same), owner).is_empty(), "same name, same ratio");
    let other_ratio = scale(&mut sheet.doc, "1:500", 500.0);
    assert!(points(&sheet.show_at(other_ratio), owner).is_empty(), "same name, other ratio");
    let other_name = scale(&mut sheet.doc, "500 metric", 0.5);
    assert!(points(&sheet.show_at(other_name), owner).is_empty(), "other name, same ratio");
}

#[test]
fn an_object_that_is_not_annotative_is_drawn_at_every_scale() {
    let mut sheet = sheet();
    let owner = sheet.doc.add_entity(text(100.0, 100.0)).unwrap();
    for scale in [sheet.s500, sheet.s1000, sheet.s2000] {
        let (low, high) = extent(&sheet.show_at(scale), owner);
        assert!((high.y - low.y - 2.0).abs() < 0.5);
    }
}

#[test]
fn mtext_is_drawn_at_the_viewports_scale() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let mut mtext = MText::with_value("HHHH", Vector3::new(100.0, 100.0, 0.0));
    mtext.height = 2.0;
    let at = |x: f64, y: f64| {
        ObjectContextKind::MText(MTextContext {
            attachment: 1,
            x_axis_dir: Vector3::UNIT_X,
            insertion: Vector3::new(x, y, 0.0),
            rect_width: 0.0,
            rect_height: 0.0,
            extents_width: 0.0,
            extents_height: 0.0,
            column_type: 0,
            columns: None,
        })
    };
    let owner = sheet.annotative(EntityType::MText(Box::new(mtext)), vec![(s500, at(100.0, 100.0)), (s2000, at(300.0, 200.0))]);
    let (low, high) = extent(&sheet.show_at(s2000), owner);
    assert!((low.x - 300.0).abs() < 4.0, "{low:?} {high:?}");
    assert!(high.y < 202.0 && low.y > 180.0, "{low:?} {high:?}");
    assert!(high.y - low.y > 6.0, "four times as tall: {low:?} {high:?}");
}

#[test]
fn mtext_heights_written_into_the_text_scale_with_it() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let mut mtext = MText::with_value("\\H3;HHHH", Vector3::new(100.0, 100.0, 0.0));
    mtext.height = 2.0;
    let at = ObjectContextKind::MText(MTextContext {
        attachment: 1,
        x_axis_dir: Vector3::UNIT_X,
        insertion: Vector3::new(100.0, 100.0, 0.0),
        rect_width: 0.0,
        rect_height: 0.0,
        extents_width: 0.0,
        extents_height: 0.0,
        column_type: 0,
        columns: None,
    });
    let owner = sheet.annotative(EntityType::MText(Box::new(mtext)), vec![(s500, at.clone()), (s2000, at)]);
    let (low, high) = extent(&sheet.show_at(s2000), owner);
    assert!(high.y - low.y > 9.5, "3 becomes 12: {low:?} {high:?}");
}

/// A paragraph that runs straight up a wall has no angle seen from above. From there only the height of its letters is
/// seen, not the length of its line.
#[test]
fn mtext_runs_up_a_wall_at_every_scale() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let mut mtext = MText::with_value("HHHH", Vector3::new(100.0, 100.0, 0.0));
    mtext.height = 2.0;
    mtext.normal = -Vector3::UNIT_Y;
    mtext.dwg_x_direction = Some(Vector3::UNIT_Z);
    let at = ObjectContextKind::MText(MTextContext {
        attachment: 1,
        x_axis_dir: Vector3::UNIT_Z,
        insertion: Vector3::new(100.0, 100.0, 0.0),
        rect_width: 0.0,
        rect_height: 0.0,
        extents_width: 0.0,
        extents_height: 0.0,
        column_type: 0,
        columns: None,
    });
    let owner = sheet.annotative(EntityType::MText(Box::new(mtext)), vec![(s500, at.clone()), (s2000, at)]);
    for (scale, height) in [(s500, 2.0), (s2000, 8.0)] {
        let (low, high) = extent(&sheet.show_at(scale), owner);
        assert!((high.x - low.x - height).abs() < 0.5, "{height} tall: {low:?} {high:?}");
        assert!(high.y - low.y < 1e-9, "in its wall: {low:?} {high:?}");
    }
}

fn dimension_block(doc: &mut CadDocument, name: &str, x: f64) -> Handle {
    let mut record = BlockRecord::new(name);
    let handle = doc.allocate_handle();
    record.set_handle(handle);
    doc.block_records.add(record).unwrap();
    let mut line = Line::from_coords(x, 50.0, 0.0, x + 10.0, 50.0, 0.0);
    line.common.owner_handle = handle;
    doc.add_entity(EntityType::Line(line)).unwrap();
    handle
}

#[test]
fn a_dimension_draws_the_block_of_the_viewports_scale() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let near = dimension_block(&mut sheet.doc, "*D1", 100.0);
    let far = dimension_block(&mut sheet.doc, "*D2", 500.0);
    let mut dimension = DimensionLinear::horizontal(Vector3::ZERO, Vector3::new(20.0, 0.0, 0.0));
    dimension.base.block_name = "*D1".to_string();
    let at = |block: Handle| {
        ObjectContextKind::Dim(DimContext {
            def_pt: Vector2::new(0.0, 0.0),
            is_def_textloc: true,
            text_rotation: 0.0,
            block,
            b293: false,
            dimtofl: false,
            dimosxd: false,
            dimatfit: false,
            dimtix: false,
            dimtmove: false,
            override_code: 0,
            has_arrow2: false,
            flip_arrow2: false,
            flip_arrow1: false,
            subtype: DimSubtype::Aligned { dimline_pt: Vector3::ZERO },
        })
    };
    let owner = sheet.annotative(
        EntityType::Dimension(Box::new(crate::entities::Dimension::Linear(dimension))),
        vec![(s500, at(near)), (s2000, at(far))],
    );
    assert!((extent(&sheet.show_at(s500), owner).0.x - 100.0).abs() < 1.0);
    assert!((extent(&sheet.show_at(s2000), owner).0.x - 500.0).abs() < 1.0);
}

#[test]
fn a_multileader_draws_the_content_of_the_viewports_scale() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let mut leader = MultiLeader::new();
    let context = |x: f64, height: f64| {
        let mut context = MultiLeader::new().context;
        context.has_text_contents = true;
        context.text_string = "HHHH".to_string();
        context.text_location = Vector3::new(x, 100.0, 0.0);
        context.text_height = height;
        context.arrowhead_size = height;
        context.leader_roots = vec![LeaderRoot {
            lines: vec![LeaderLine {
                points: vec![Vector3::new(50.0, 50.0, 0.0), Vector3::new(x - 5.0, 100.0, 0.0)],
                ..LeaderLine::default()
            }],
            connection_point: Vector3::new(x - 5.0, 100.0, 0.0),
            direction: Vector3::UNIT_X,
            ..LeaderRoot::default()
        }];
        context
    };
    leader.context = context(100.0, 2.0);
    let owner = sheet.annotative(
        EntityType::MultiLeader(Box::new(leader)),
        vec![(s500, ObjectContextKind::MLeader(context(100.0, 2.0))), (s2000, ObjectContextKind::MLeader(context(600.0, 8.0)))],
    );
    assert!(extent(&sheet.show_at(s500), owner).1.x < 200.0);
    assert!(extent(&sheet.show_at(s2000), owner).1.x > 595.0);
}

fn annotative_dim_style(doc: &mut CadDocument) {
    let mut style = DimStyle::new("ANNO");
    style.set_handle(doc.allocate_handle());
    style.dimscale = 0.0;
    style.dimasz = 2.0;
    style.dimtxt = 2.0;
    style.dimgap = 0.5;
    style.annotative = true;
    doc.dim_styles.add(style).unwrap();
}

#[test]
fn a_leader_draws_the_vertices_and_arrow_of_the_viewports_scale() {
    let mut sheet = sheet();
    annotative_dim_style(&mut sheet.doc);
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let path = |end: f64| vec![Vector3::new(100.0, 100.0, 0.0), Vector3::new(end, 100.0, 0.0)];
    let mut leader = Leader::new();
    leader.vertices = path(150.0);
    leader.dimension_style = "ANNO".to_string();
    leader.arrow_enabled = true;
    leader.arrow_size = 0.0;
    leader.hookline_enabled = false;
    let at = |end: f64| {
        ObjectContextKind::Leader(LeaderContext {
            points: path(end),
            x_direction: Vector3::UNIT_X,
            annotation_enabled: true,
            insertion_offset: Vector3::ZERO,
            endpoint_projection: Vector3::ZERO,
        })
    };
    let owner = sheet.annotative(EntityType::Leader(Box::new(leader)), vec![(s500, at(150.0)), (s2000, at(400.0))]);
    let near = sheet.show_at(s500);
    let (low, high) = extent(&near, owner);
    assert!((high.x - 150.0).abs() < 0.5, "{low:?} {high:?}");
    assert!(high.y - low.y < 1.0, "arrow 2 x 0.5: {low:?} {high:?}");
    let far = sheet.show_at(s2000);
    let (low, high) = extent(&far, owner);
    assert!((high.x - 400.0).abs() < 0.5, "{low:?} {high:?}");
    assert!(high.y - low.y > 1.0, "arrow 2 x 2: {low:?} {high:?}");
}

#[test]
fn a_tolerance_is_placed_for_the_viewports_scale() {
    let mut sheet = sheet();
    annotative_dim_style(&mut sheet.doc);
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let mut frame = Tolerance::new();
    frame.insertion_point = Vector3::new(100.0, 100.0, 0.0);
    frame.direction = Vector3::UNIT_X;
    frame.text = "0.05%%v%%vA".to_string();
    frame.dimension_style_name = "ANNO".to_string();
    let at = |x: f64| ObjectContextKind::Fcf {
        location: Vector3::new(x, 100.0, 0.0),
        horizontal_direction: Vector3::UNIT_X,
    };
    let owner = sheet.annotative(EntityType::Tolerance(Box::new(frame)), vec![(s500, at(100.0)), (s2000, at(500.0))]);
    let (low, high) = extent(&sheet.show_at(s500), owner);
    assert!((low.x - 100.0).abs() < 2.0, "{low:?} {high:?}");
    let (low, high) = extent(&sheet.show_at(s2000), owner);
    assert!((low.x - 500.0).abs() < 8.0, "{low:?} {high:?}");
}

#[test]
fn a_hatch_draws_the_pattern_of_the_viewports_scale() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let lines = |spacing: f64| {
        vec![HatchPatternLine {
            angle: 0.0,
            base_point: Vector2::new(0.0, 0.0),
            offset: Vector2::new(0.0, spacing),
            dash_lengths: Vec::new(),
        }]
    };
    let mut hatch = Hatch::new();
    hatch.is_solid = false;
    hatch.pattern.name = "LINES".to_string();
    // What the entity itself holds is not what any scale shows.
    hatch.pattern.lines = lines(50.0);
    hatch.paths = vec![BoundaryPath {
        edges: vec![BoundaryEdge::Polyline(PolylineEdge::new(
            vec![Vector2::new(100.0, 100.5), Vector2::new(200.0, 100.5), Vector2::new(200.0, 179.5), Vector2::new(100.0, 179.5)],
            true,
        ))],
        ..BoundaryPath::new()
    }];
    let at = |spacing: f64| {
        ObjectContextKind::HatchScale(HatchScaleContext {
            pattern_lines: lines(spacing),
            pattern_scale: 1.0,
            pattern_base: Vector3::ZERO,
            loops: Vec::new(),
        })
    };
    let owner = sheet.annotative(EntityType::Hatch(Box::new(hatch)), vec![(s500, at(5.0)), (s2000, at(20.0))]);
    let fine = points(&sheet.show_at(s500), owner).len();
    let coarse = points(&sheet.show_at(s2000), owner).len();
    assert!(fine >= 24, "a line every 5: {fine} points");
    assert!(coarse > 0 && coarse <= 14, "a line every 20: {coarse} points");
}

#[test]
fn text_matching_the_layout_stays_level_in_a_twisted_viewport() {
    let mut sheet = sheet();
    let s500 = sheet.s500;
    let Some(EntityType::Viewport(viewport)) = sheet.doc.get_entity_mut(sheet.viewport) else {
        panic!("viewport");
    };
    viewport.twist_angle = 0.7;
    let turned = sheet.annotative(text(100.0, 100.0), vec![(s500, text_kind(100.0, 100.0, 0.0))]);
    let mut matching = text(100.0, 300.0);
    let mut orientation = ExtendedDataRecord::new("AcadAnnoPO");
    orientation.add_value(XDataValue::Integer16(1));
    matching.common_mut().extended_data.add_record(orientation);
    let level = sheet.annotative(matching, vec![(s500, text_kind(100.0, 300.0, 0.0))]);
    let scene = sheet.show_at(s500);
    let (low, high) = extent(&scene, level);
    assert!(high.y - low.y < 2.6, "level: {low:?} {high:?}");
    let (low, high) = extent(&scene, turned);
    assert!(high.y - low.y > 4.0, "turned with the view: {low:?} {high:?}");
}

#[test]
fn a_leaders_dimscale_override_does_not_size_its_arrow() {
    let mut sheet = sheet();
    annotative_dim_style(&mut sheet.doc);
    let s500 = sheet.s500;
    let path = vec![Vector3::new(100.0, 100.0, 0.0), Vector3::new(150.0, 100.0, 0.0)];
    let mut leader = Leader::new();
    leader.vertices = path.clone();
    leader.dimension_style = "ANNO".to_string();
    leader.arrow_enabled = true;
    leader.hookline_enabled = false;
    leader.arrow_size = 4.0;
    // As an editor stores them: the arrow as a paper size, and a DIMSCALE of 1.
    let mut record = ExtendedDataRecord::new("ACAD");
    for value in [
        XDataValue::String("DSTYLE".to_string()),
        XDataValue::ControlString("{".to_string()),
        XDataValue::Integer16(41),
        XDataValue::Real(4.0),
        XDataValue::Integer16(40),
        XDataValue::Real(1.0),
        XDataValue::ControlString("}".to_string()),
    ] {
        record.add_value(value);
    }
    leader.common.extended_data.add_record(record);
    let context = ObjectContextKind::Leader(LeaderContext {
        points: path,
        x_direction: Vector3::UNIT_X,
        annotation_enabled: true,
        insertion_offset: Vector3::ZERO,
        endpoint_projection: Vector3::ZERO,
    });
    let owner = sheet.annotative(EntityType::Leader(Box::new(leader)), vec![(s500, context)]);
    let (low, high) = extent(&sheet.show_at(s500), owner);
    let height = high.y - low.y;
    // A closed filled arrow is one third as wide as it is long.
    assert!((height - 2.0 / 3.0).abs() < 1e-9, "arrow 4 x 0.5: {low:?} {high:?}");
}

#[test]
fn a_leader_too_short_for_its_arrow_at_the_viewports_scale_is_drawn_without_one() {
    let mut sheet = sheet();
    annotative_dim_style(&mut sheet.doc);
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    // DIMASZ 2: an arrow of 1 at 1:500 and of 4 at 1:2000, on a first segment of 7.
    let path = vec![Vector3::new(100.0, 100.0, 0.0), Vector3::new(107.0, 100.0, 0.0)];
    let mut leader = Leader::new();
    leader.vertices = path.clone();
    leader.dimension_style = "ANNO".to_string();
    leader.arrow_enabled = true;
    leader.hookline_enabled = false;
    let context = || {
        ObjectContextKind::Leader(LeaderContext {
            points: path.clone(),
            x_direction: Vector3::UNIT_X,
            annotation_enabled: true,
            insertion_offset: Vector3::ZERO,
            endpoint_projection: Vector3::ZERO,
        })
    };
    let owner = sheet.annotative(EntityType::Leader(Box::new(leader)), vec![(s500, context()), (s2000, context())]);
    let (low, high) = extent(&sheet.show_at(s500), owner);
    assert!(high.y - low.y > 0.3, "with its arrow: {low:?} {high:?}");
    let (low, high) = extent(&sheet.show_at(s2000), owner);
    assert!(high.y - low.y < 0.05, "without: {low:?} {high:?}");
}

#[test]
fn a_label_inside_a_reference_is_drawn_where_its_scale_puts_it() {
    let mut sheet = sheet();
    let (s500, s2000) = (sheet.s500, sheet.s2000);
    let mut record = BlockRecord::new("XR");
    let block = sheet.doc.allocate_handle();
    record.set_handle(block);
    sheet.doc.block_records.add(record).unwrap();
    let mut label = text(100.0, 100.0);
    label.common_mut().owner_handle = block;
    let label = sheet.annotative(label, vec![(s500, text_kind(100.0, 100.0, 0.0)), (s2000, text_kind(9000.0, 9000.0, 0.0))]);
    let insert = crate::entities::Insert::new("XR", Vector3::ZERO);
    sheet.doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    // The window is on the 1:2000 copy; the stored one is far outside it.
    let viewport = sheet.viewport;
    let Some(EntityType::Viewport(v)) = sheet.doc.get_entity_mut(viewport) else {
        panic!("viewport");
    };
    v.view_center = Vector3::new(9000.0, 9000.0, 0.0);
    assert!(!points(&sheet.show_at(s2000), label).is_empty());
}

#[test]
fn text_matching_the_layout_stays_level_in_a_reference_placed_turned() {
    let mut sheet = sheet();
    let s500 = sheet.s500;
    let mut record = BlockRecord::new("XR");
    let block = sheet.doc.allocate_handle();
    record.set_handle(block);
    sheet.doc.block_records.add(record).unwrap();
    let mut label = text(100.0, 100.0);
    label.common_mut().owner_handle = block;
    let mut orientation = ExtendedDataRecord::new("AcadAnnoPO");
    orientation.add_value(XDataValue::Integer16(1));
    label.common_mut().extended_data.add_record(orientation);
    let label = sheet.annotative(label, vec![(s500, text_kind(100.0, 100.0, 0.0))]);
    let insert = crate::entities::Insert::new("XR", Vector3::ZERO).with_rotation(0.7);
    sheet.doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let (low, high) = extent(&sheet.show_at(s500), label);
    assert!(high.y - low.y < 2.6, "level: {low:?} {high:?}");
}
