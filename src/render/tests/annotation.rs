//! Annotation entities drawn as AutoCAD shows them, not as EXPLODE leaves
//! them: TOLERANCE, MLINE, MLEADER, LEADER, and TABLE and DIMENSION without
//! a stored graphics block.

use super::*;
use crate::entities::{
    BlockAttribute, CellRange, CellStyle, CellStylePropertyFlags, Dimension, DimensionAngular3Pt,
    DimensionRadius, Leader, LeaderPathType, MLine, MLineJustification, MultiLeaderBuilder,
    MultiLeaderPathType, Table, TableCell, TextAttachmentType, Tolerance,
};
use crate::objects::{MLineStyle, MLineStyleElement, MultiLeaderStyle};
use crate::render::Scene;

const NEAR: f64 = 1e-6;

fn at(point: Vector3, x: f64, y: f64) -> bool {
    (point.x - x).abs() < NEAR && (point.y - y).abs() < NEAR
}

/// Whether some stroke draws the straight segment from `a` to `b` in one
/// piece, either way round.
fn has_segment(scene: &Scene, a: (f64, f64), b: (f64, f64)) -> bool {
    segment_stroke(scene, a, b).is_some()
}

fn segment_stroke(scene: &Scene, a: (f64, f64), b: (f64, f64)) -> Option<&super::super::Stroke> {
    scene.strokes.iter().find(|stroke| {
        stroke.points.windows(2).any(|pair| {
            (at(pair[0], a.0, a.1) && at(pair[1], b.0, b.1))
                || (at(pair[0], b.0, b.1) && at(pair[1], a.0, a.1))
        })
    })
}

/// How far `(x, y)` is from the nearest stroke.
fn distance_to_strokes(scene: &Scene, x: f64, y: f64) -> f64 {
    let mut nearest = f64::MAX;
    for stroke in &scene.strokes {
        for pair in stroke.points.windows(2) {
            let (ax, ay, bx, by) = (pair[0].x, pair[0].y, pair[1].x, pair[1].y);
            let (dx, dy) = (bx - ax, by - ay);
            let length = dx * dx + dy * dy;
            let t = if length > 0.0 {
                (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            nearest = nearest.min((ax + dx * t - x).hypot(ay + dy * t - y));
        }
    }
    nearest
}

/// Left, bottom, right and top of the strokes that lie wholly inside the
/// open rectangle: the ink of what a box holds, without the box.
fn ink_inside(scene: &Scene, left: f64, bottom: f64, right: f64, top: f64) -> Option<[f64; 4]> {
    let mut ink = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for stroke in &scene.strokes {
        let inside = stroke.points.iter().all(|p| {
            p.x > left + NEAR && p.x < right - NEAR && p.y > bottom + NEAR && p.y < top - NEAR
        });
        if !inside {
            continue;
        }
        for p in &stroke.points {
            ink = [
                ink[0].min(p.x),
                ink[1].min(p.y),
                ink[2].max(p.x),
                ink[3].max(p.y),
            ];
        }
    }
    (ink[0] <= ink[2]).then_some(ink)
}

/// Advance of `text` in the built-in stroke font at `height`.
fn advance(text: &str, height: f64) -> f64 {
    let font = super::super::stroke_font::font();
    text.chars()
        .map(|ch| font.glyph_for_char(ch).1 * height / font.above())
        .sum()
}

fn standard_dimstyle(doc: &mut CadDocument) -> &mut crate::tables::DimStyle {
    doc.dim_styles.get_mut("Standard").unwrap()
}

// ---------------------------------------------------------------------------
// TOLERANCE
// ---------------------------------------------------------------------------

/// Advance of a geometric characteristic symbol and of the diameter sign in
/// the GDT font, in cap heights.
const GDT_SYMBOL: f64 = 35.5 / 21.0;
const GDT_DIAMETER: f64 = 24.0 / 21.0;

fn frame_document(text: &str) -> CadDocument {
    let mut doc = doc();
    let style = standard_dimstyle(&mut doc);
    style.dimtxt = 2.0;
    style.dimgap = 0.5;
    style.dimscale = 1.0;
    style.dimclrd = 1;
    style.dimclrt = 3;
    doc.add_entity(EntityType::Tolerance(Box::new(Tolerance::with_text(
        Vector3::new(10.0, 20.0, 0.0),
        text,
    ))))
    .unwrap();
    doc
}

#[test]
fn tolerance_draws_a_feature_control_frame() {
    let doc = frame_document("{\\Fgdt;j}%%v{\\Fgdt;n}0.05%%vA");
    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.fallback_kinds().contains(&"Tolerance"));

    // Text 2 high with a gap of 0.5 all round: boxes 3 high, as wide as
    // what they hold plus the gap either side, the insertion point at the
    // middle of the frame's left end.
    let (height, gap) = (2.0, 0.5);
    let widths = [
        GDT_SYMBOL * height + 2.0 * gap,
        GDT_DIAMETER * height + advance("0.05", height) + 2.0 * gap,
        advance("A", height) + 2.0 * gap,
    ];
    let (bottom, top) = (20.0 - height / 2.0 - gap, 20.0 + height / 2.0 + gap);
    let mut x = 10.0;
    let mut edges = vec![x];
    for width in widths {
        x += width;
        edges.push(x);
    }
    for edge in &edges {
        assert!(
            has_segment(&scene, (*edge, bottom), (*edge, top)),
            "no box edge at x = {edge}"
        );
    }
    assert!(has_segment(&scene, (edges[0], top), (edges[3], top)));
    assert!(has_segment(&scene, (edges[0], bottom), (edges[3], bottom)));
    // The frame takes DIMCLRD, the text DIMCLRT.
    let frame = segment_stroke(&scene, (edges[0], top), (edges[3], top)).unwrap();
    assert_eq!(frame.style.rgb, [255, 0, 0]);

    // The position symbol stands in the first box, centred on the frame's
    // middle line; the datum letter in the last, on the baseline a gap above
    // the frame's bottom.
    let symbol = ink_inside(&scene, edges[0], bottom, edges[1], top).expect("a symbol");
    assert!(
        ((symbol[1] + symbol[3]) / 2.0 - 20.0).abs() < 0.05,
        "{symbol:?}"
    );
    let letter = ink_inside(&scene, edges[2], bottom, edges[3], top).expect("a datum letter");
    assert!((letter[1] - (bottom + gap)).abs() < 0.05, "{letter:?}");
    assert!((letter[3] - (top - gap)).abs() < 0.1, "{letter:?}");
    let green = scene
        .strokes
        .iter()
        .filter(|s| s.style.rgb == [0, 255, 0])
        .count();
    assert!(green > 0, "the text is not in DIMCLRT");
}

#[test]
fn tolerance_rows_stack_and_share_a_repeated_symbol() {
    let doc = frame_document("{\\Fgdt;j}%%v0.1%%vA^J{\\Fgdt;j}%%v0.05");
    let scene = compile(&doc, &CompileOptions::default());
    let (height, gap) = (2.0, 0.5);
    let symbol = GDT_SYMBOL * height + 2.0 * gap;
    let first = symbol + advance("0.1", height) + advance("A", height) + 4.0 * gap;
    let second = symbol + advance("0.05", height) + 2.0 * gap;
    // Rows 3 high: the first about the insertion point, the second below.
    let (top, middle, bottom) = (21.5, 18.5, 15.5);
    assert!(has_segment(&scene, (10.0, top), (10.0 + first, top)));
    assert!(has_segment(&scene, (10.0, bottom), (10.0 + second, bottom)));
    // The same characteristic on both lines: its box runs over both, with
    // the symbol once, in the middle of it.
    assert!(
        distance_to_strokes(&scene, 10.2, middle) > 0.05,
        "the symbol box is divided"
    );
    let ink = ink_inside(&scene, 10.0, bottom, 10.0 + symbol, top).expect("one symbol");
    assert!(((ink[1] + ink[3]) / 2.0 - middle).abs() < 0.05, "{ink:?}");
    assert!(has_segment(
        &scene,
        (10.0 + symbol, middle),
        (10.0 + first, middle)
    ));
    assert!(has_segment(
        &scene,
        (10.0 + symbol, top),
        (10.0 + symbol, middle)
    ));
    assert!(has_segment(
        &scene,
        (10.0 + symbol, middle),
        (10.0 + symbol, bottom)
    ));
}

#[test]
fn tolerance_frame_turns_with_its_direction() {
    let mut doc = doc();
    let style = standard_dimstyle(&mut doc);
    style.dimtxt = 2.0;
    style.dimgap = 0.5;
    style.dimscale = 1.0;
    let mut tolerance = Tolerance::with_text(Vector3::ZERO, "A");
    tolerance.direction = Vector3::UNIT_Y;
    doc.add_entity(EntityType::Tolerance(Box::new(tolerance))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    // The frame's left end, across the direction, through the insertion point.
    assert!(has_segment(&scene, (-1.5, 0.0), (1.5, 0.0)));
    let width = advance("A", 2.0) + 1.0;
    assert!(has_segment(&scene, (-1.5, width), (1.5, width)));
}

#[test]
fn tolerance_symbols_come_from_gdt_shx_when_the_font_is_supplied() {
    // A GDT font whose `j` is one stroke along the baseline, 21 units long in
    // a font 21 units high.
    let font = super::super::shx::write_shapes10(&[
        (0, "GDT".to_string(), vec![21, 7, 0, 0]),
        (106, String::new(), vec![1, 8, 21, 0, 0]),
    ]);
    let doc = frame_document("{\\Fgdt;j}");
    let scene = compile(
        &doc,
        &CompileOptions {
            font_files: vec![("gdt.shx".to_string(), font.into())],
            ..CompileOptions::default()
        },
    );
    // One box, the symbol's advance (one text height) and two gaps wide.
    assert!(has_segment(&scene, (13.0, 18.5), (13.0, 21.5)));
    assert!(
        has_segment(&scene, (10.5, 19.0), (12.5, 19.0)),
        "the font's stroke"
    );
}

// ---------------------------------------------------------------------------
// MLINE
// ---------------------------------------------------------------------------

fn add_mline_style(doc: &mut CadDocument, mut style: MLineStyle) -> Handle {
    let handle = doc.allocate_handle();
    style.handle = handle;
    doc.objects.insert(handle, ObjectType::MLineStyle(style));
    handle
}

fn mline_of(style: Handle, name: &str, elements: usize, points: &[(f64, f64)]) -> MLine {
    let mut mline = MLine::new();
    mline.style_handle = Some(style);
    mline.style_name = name.to_string();
    mline.style_element_count = elements;
    for (x, y) in points {
        mline.add_vertex(Vector3::new(*x, *y, 0.0));
    }
    mline
}

fn has_colored_segment(scene: &Scene, a: (f64, f64), b: (f64, f64), rgb: [u8; 3]) -> bool {
    segment_stroke(scene, a, b).is_some_and(|stroke| stroke.style.rgb == rgb)
}

#[test]
fn mline_draws_every_style_element_at_its_offset() {
    let mut doc = doc();
    let mut style = MLineStyle::new("THREE");
    style.add_element(MLineStyleElement::with_color(0.5, Color::RED));
    style.add_element(MLineStyleElement::new(0.0));
    style.add_element(MLineStyleElement::with_color(-0.5, Color::BLUE));
    let style = add_mline_style(&mut doc, style);
    let mut mline = mline_of(
        style,
        "THREE",
        3,
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
    );
    mline.justification = MLineJustification::Bottom;
    mline.scale_factor = 2.0;
    mline.close();
    doc.add_entity(EntityType::MLine(Box::new(mline))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    // Bottom justification puts the lowest element (-0.5) on the vertices;
    // the others lie 1 and 2 to the left (scale 2), mitered at the corners.
    for (inset, rgb) in [
        (0.0, [0, 0, 255]),
        (1.0, [255, 255, 255]),
        (2.0, [255, 0, 0]),
    ] {
        let (low, high) = (inset, 10.0 - inset);
        let corners = [(low, low), (high, low), (high, high), (low, high)];
        for index in 0..4 {
            let (a, b) = (corners[index], corners[(index + 1) % 4]);
            assert!(
                has_colored_segment(&scene, a, b, rgb),
                "no {rgb:?} element from {a:?} to {b:?}"
            );
        }
    }
    assert_eq!(scene.strokes.len(), 12);
    assert!(scene.fills.is_empty());
}

#[test]
fn mline_caps_joints_and_fill_follow_the_style() {
    let mut doc = doc();
    let mut style = MLineStyle::new("CAPS");
    style.add_element(MLineStyleElement::new(0.5));
    style.add_element(MLineStyleElement::new(-0.5));
    style.flags.start_square_cap = true;
    style.flags.end_round_cap = true;
    style.flags.display_joints = true;
    style.flags.fill_on = true;
    style.fill_color = Color::GREEN;
    let style = add_mline_style(&mut doc, style);
    let mline = mline_of(style, "CAPS", 2, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
    doc.add_entity(EntityType::MLine(Box::new(mline))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    // The two elements, mitered at the corner.
    assert!(has_segment(&scene, (0.0, 0.5), (9.5, 0.5)));
    assert!(has_segment(&scene, (9.5, 0.5), (9.5, 10.0)));
    assert!(has_segment(&scene, (0.0, -0.5), (10.5, -0.5)));
    assert!(has_segment(&scene, (10.5, -0.5), (10.5, 10.0)));
    // A line across the start, the joint at the corner, an arc round the end.
    assert!(has_segment(&scene, (0.0, -0.5), (0.0, 0.5)));
    assert!(has_segment(&scene, (9.5, 0.5), (10.5, -0.5)));
    assert!(
        distance_to_strokes(&scene, 10.0, 10.5) < 1e-3,
        "no arc over the end"
    );
    assert!(
        distance_to_strokes(&scene, 10.0, 10.0) > 0.4,
        "the end is closed by a line"
    );
    // The fill, in the style's fill colour, under both segments and the cap.
    assert!(!scene.fills.is_empty());
    assert!(scene.fills.iter().all(|fill| fill.style.rgb == [0, 255, 0]));
    for (x, y) in [(5.0, 0.0), (10.0, 5.0), (10.2, -0.2), (10.0, 10.3)] {
        assert!(
            scene.fills.iter().any(|fill| covered(fill, x, y)),
            "no fill at {x}, {y}"
        );
    }
    assert!(!scene.fills.iter().any(|fill| covered(fill, 5.0, 1.0)));
}

#[test]
fn mline_stored_segment_parameters_place_and_break_the_elements() {
    let mut doc = doc();
    let mut mline = MLine::from_points(&[Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0)]);
    // Top justification as a drawing stores it: the upper element through
    // the vertices, the lower one unit down, the upper one cut from 2 to 3
    // (MLEDIT) and the lower one starting 1 along.
    mline.vertices[0].segments[0].parameters = vec![0.0, 0.0, 2.0, 3.0];
    mline.vertices[0].segments[1].parameters = vec![-1.0, 1.0];
    mline.vertices[1].segments[0].parameters = vec![0.0, 0.0];
    mline.vertices[1].segments[1].parameters = vec![-1.0, 0.0];
    doc.add_entity(EntityType::MLine(Box::new(mline))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(has_segment(&scene, (0.0, 0.0), (2.0, 0.0)));
    assert!(has_segment(&scene, (3.0, 0.0), (10.0, 0.0)));
    assert!(has_segment(&scene, (1.0, -1.0), (10.0, -1.0)));
    assert!(distance_to_strokes(&scene, 2.5, 0.0) > 0.4);
    assert!(distance_to_strokes(&scene, 0.5, -1.0) > 0.4);
    assert_eq!(scene.strokes.len(), 3);
}

#[test]
fn mline_element_takes_its_own_linetype() {
    let mut doc = doc();
    add_dashed(&mut doc);
    let mut style = MLineStyle::new("DASH");
    style.add_element(MLineStyleElement::new(0.5));
    style.add_element(MLineStyleElement::full(-0.5, Color::ByLayer, "DASHED"));
    let style = add_mline_style(&mut doc, style);
    let mline = mline_of(style, "DASH", 2, &[(0.0, 0.0), (10.0, 0.0)]);
    doc.add_entity(EntityType::MLine(Box::new(mline))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(
        has_segment(&scene, (0.0, 0.5), (10.0, 0.5)),
        "the continuous element"
    );
    let lower: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.iter().all(|p| (p.y + 0.5).abs() < NEAR))
        .collect();
    assert!(
        lower.len() > 1 || lower.iter().any(|stroke| stroke.pattern.is_some()),
        "the dashed element is drawn continuous"
    );
}

#[test]
fn tolerance_without_a_style_takes_the_sizes_its_record_stores() {
    // An R13 or R14 record stores the height and the gap; they stand in
    // when the drawing has no style for the entity, and 0 (nothing stored)
    // leaves DIMTXT 0.18 and DIMGAP 0.09 of the standard style.
    let frame = |height: f64, gap: f64| {
        let mut doc = doc();
        let mut tolerance = Tolerance::with_text(Vector3::new(10.0, 20.0, 0.0), "A");
        tolerance.dimension_style_name = "MISSING".to_string();
        tolerance.text_height = height;
        tolerance.dimension_gap = gap;
        doc.add_entity(EntityType::Tolerance(Box::new(tolerance))).unwrap();
        compile(&doc, &CompileOptions::default())
    };
    let stored = frame(2.0, 0.5);
    assert!(has_segment(&stored, (10.0, 18.5), (10.0, 21.5)));
    let none = frame(0.0, 0.0);
    assert!(has_segment(&none, (10.0, 19.82), (10.0, 20.18)));
}

/// The `ACAD` `DSTYLE` extended data that overrides dimension style values
/// given by handle on one entity.
fn handle_overrides(pairs: &[(i16, Handle)]) -> crate::xdata::ExtendedDataRecord {
    use crate::xdata::{ExtendedDataRecord, XDataValue};
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::String("DSTYLE".into()));
    record.add_value(XDataValue::ControlString("{".into()));
    for (code, handle) in pairs {
        record.add_value(XDataValue::Integer16(*code));
        record.add_value(XDataValue::Handle(*handle));
    }
    record.add_value(XDataValue::ControlString("}".into()));
    record
}

#[test]
fn tolerance_takes_the_text_style_its_own_overrides_name() {
    // DIMTXSTY overridden on the entity (group 340, a handle): a text style
    // with a fixed height of 4, which then is the text height whatever
    // DIMTXT says. The boxes are 4 plus the gap either side high.
    let mut doc = frame_document("A");
    let mut fixed = TextStyle::new("FIXED");
    let handle = doc.allocate_handle();
    fixed.set_handle(handle);
    fixed.height = 4.0;
    doc.text_styles.add(fixed).unwrap();
    let plain = compile(&doc, &CompileOptions::default());
    assert!(has_segment(&plain, (10.0, 18.5), (10.0, 21.5)));

    let tolerance = doc
        .entities_mut()
        .find(|entity| matches!(entity, EntityType::Tolerance(_)))
        .unwrap();
    tolerance
        .common_mut()
        .extended_data
        .add_record(handle_overrides(&[(340, handle)]));
    let scene = compile(&doc, &CompileOptions::default());
    assert!(
        has_segment(&scene, (10.0, 17.5), (10.0, 22.5)),
        "the frame is not as high as the overriding text style's text"
    );
}

// ---------------------------------------------------------------------------
// LEADER
// ---------------------------------------------------------------------------

fn leader_of(points: &[(f64, f64, f64)]) -> Leader {
    let mut leader = Leader::new();
    for (x, y, z) in points {
        leader.add_vertex(Vector3::new(*x, *y, *z));
    }
    leader
}

#[test]
fn leader_dot_arrowhead_is_a_dot_of_dimasz() {
    let mut doc = doc();
    let mut record = BlockRecord::new("_Dot");
    let dot = doc.allocate_handle();
    record.set_handle(dot);
    doc.block_records.add(record).unwrap();
    let style = standard_dimstyle(&mut doc);
    style.dimasz = 2.0;
    style.dimscale = 1.5;
    style.dimldrblk = dot;
    doc.add_entity(EntityType::Leader(Box::new(leader_of(&[
        (0.0, 0.0, 0.0),
        (20.0, 0.0, 0.0),
        (30.0, 10.0, 0.0),
    ]))))
    .unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    // DIMASZ 2 at DIMSCALE 1.5: a filled dot 3 across on the leader's tip.
    let reach = scene
        .fills
        .iter()
        .flat_map(|fill| &fill.triangles)
        .map(|p| p.x.hypot(p.y))
        .fold(0.0, f64::max);
    assert!(!scene.fills.is_empty(), "no arrowhead");
    assert!(
        (reach - 1.5).abs() < 0.02,
        "the dot reaches {reach} from the tip"
    );
    assert!(scene.fills.iter().any(|fill| covered(fill, 0.0, 1.0)));
    assert!(scene.fills.iter().any(|fill| covered(fill, -1.0, 0.0)));
    // The line stops at the dot and goes on to the last vertex.
    assert!(distance_to_strokes(&scene, 1.5, 0.0) < 1e-6);
    assert!(distance_to_strokes(&scene, 1.0, 0.0) > 0.4);
    assert!(distance_to_strokes(&scene, 25.0, 5.0) < 1e-6);
}

#[test]
fn leader_takes_the_arrowhead_its_own_overrides_name() {
    // DIMLDRBLK overridden on the entity (group 341, a handle): the dot
    // instead of the style's closed filled arrow.
    let mut doc = doc();
    let mut record = BlockRecord::new("_Dot");
    let dot = doc.allocate_handle();
    record.set_handle(dot);
    doc.block_records.add(record).unwrap();
    let style = standard_dimstyle(&mut doc);
    style.dimasz = 2.0;
    style.dimscale = 1.0;
    let mut leader = leader_of(&[(0.0, 0.0, 0.0), (20.0, 0.0, 0.0), (30.0, 10.0, 0.0)]);
    leader
        .common
        .extended_data
        .add_record(handle_overrides(&[(341, dot)]));
    doc.add_entity(EntityType::Leader(Box::new(leader))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    // A dot DIMASZ across is centred on the tip: it reaches behind it,
    // where the arrow has nothing.
    assert!(scene.fills.iter().any(|fill| covered(fill, -0.5, 0.0)));
}

#[test]
fn leader_arrow_is_dimasz_long_and_left_out_on_a_short_first_segment() {
    let leader = |first: f64| {
        let mut doc = doc();
        let style = standard_dimstyle(&mut doc);
        style.dimasz = 2.0;
        style.dimscale = 1.0;
        doc.add_entity(EntityType::Leader(Box::new(leader_of(&[
            (0.0, 0.0, 0.0),
            (first, 0.0, 0.0),
            (first + 5.0, 5.0, 0.0),
        ]))))
        .unwrap();
        compile(&doc, &CompileOptions::default())
    };
    // The closed filled arrow: DIMASZ long, a third of that wide.
    let scene = leader(10.0);
    let corners: Vec<Vector3> = scene
        .fills
        .iter()
        .flat_map(|f| f.triangles.clone())
        .collect();
    for (x, y) in [(0.0, 0.0), (2.0, 1.0 / 3.0), (2.0, -1.0 / 3.0)] {
        assert!(
            corners.iter().any(|p| at(*p, x, y)),
            "no arrow corner at {x}, {y}"
        );
    }
    assert!(corners.iter().all(|p| p.x <= 2.0 + NEAR));
    // A first segment shorter than two arrows has no arrowhead.
    let scene = leader(3.0);
    assert!(scene.fills.is_empty());
    assert!(has_segment(&scene, (0.0, 0.0), (3.0, 0.0)));
}

#[test]
fn leader_hook_line_runs_one_arrow_toward_the_annotation() {
    let mut doc = doc();
    let style = standard_dimstyle(&mut doc);
    style.dimasz = 2.0;
    style.dimscale = 1.0;
    let mut leader = leader_of(&[(0.0, 0.0, 0.0), (10.0, 10.0, 0.0)]);
    leader.hookline_enabled = true;
    doc.add_entity(EntityType::Leader(Box::new(leader))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    // The last vertex is where the hook ends: the leader's last segment
    // runs to one arrow before it, and nothing is drawn past it.
    assert!(has_segment(&scene, (8.0, 10.0), (10.0, 10.0)));
    assert!(distance_to_strokes(&scene, 4.0, 5.0) < 1e-6);
    assert!(distance_to_strokes(&scene, 9.5, 9.5) > 0.3);
    assert!(distance_to_strokes(&scene, 11.0, 10.0) > 0.9);
}

#[test]
fn spline_leader_passes_through_its_vertices_and_keeps_its_elevation() {
    let mut doc = doc();
    let mut leader = leader_of(&[(0.0, 0.0, 5.0), (10.0, 10.0, 5.0), (20.0, 10.0, 5.0)]);
    leader.path_type = LeaderPathType::Spline;
    leader.arrow_enabled = false;
    doc.add_entity(EntityType::Leader(Box::new(leader))).unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.strokes.is_empty());
    for (x, y) in [(0.0, 0.0), (10.0, 10.0), (20.0, 10.0)] {
        let off = distance_to_strokes(&scene, x, y);
        assert!(
            off < 0.05,
            "the curve misses the vertex at {x}, {y} by {off}"
        );
    }
    assert!(scene
        .strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .all(|p| (p.z - 5.0).abs() < NEAR));
}

// ---------------------------------------------------------------------------
// MLEADER
// ---------------------------------------------------------------------------

/// A multileader with one leader from the origin to a landing at (10, 10),
/// 2 long, and its content at `content`.
fn callout(builder: MultiLeaderBuilder) -> crate::entities::MultiLeader {
    let mut leader = builder
        .leader_line(vec![Vector3::ZERO])
        .arrowhead_size(1.0)
        .build();
    let root = &mut leader.context.leader_roots[0];
    root.connection_point = Vector3::new(10.0, 10.0, 0.0);
    root.direction = Vector3::UNIT_X;
    root.landing_distance = 2.0;
    leader.context.landing_gap = 0.5;
    leader
}

#[test]
fn mleader_block_content_is_inserted_with_its_attribute_values() {
    let mut doc = doc();
    let mut record = BlockRecord::new("TAG");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 1.0);
    circle.common.owner_handle = block;
    doc.add_entity(EntityType::Circle(circle)).unwrap();
    let mut definition = AttributeDefinition::new("N".into(), "Number".into(), "N".into())
        .with_position(Vector3::new(-0.25, -0.25, 0.0))
        .with_height(0.5);
    definition.common.owner_handle = block;
    let definition = doc
        .add_entity(EntityType::AttributeDefinition(Box::new(definition)))
        .unwrap();

    let mut leader = callout(MultiLeaderBuilder::new().block(block, Vector3::new(14.0, 10.0, 0.0)));
    leader.content_type = crate::entities::LeaderContentType::Block;
    leader.context.block_content_scale = Vector3::new(2.0, 2.0, 2.0);
    leader.block_attributes = vec![BlockAttribute {
        attribute_definition_handle: Some(definition),
        index: 0,
        width: 0.0,
        text: "7".to_string(),
    }];
    doc.add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    // The block's circle, twice its size, about the content point.
    let on_circle = |stroke: &&super::super::Stroke| {
        stroke.points.len() > 8
            && stroke
                .points
                .iter()
                .all(|p| ((p.x - 14.0).hypot(p.y - 10.0) - 2.0).abs() < 0.02)
    };
    assert!(
        scene.strokes.iter().any(|s| on_circle(&s)),
        "the block is not drawn"
    );
    // The attribute shows the multileader's value: a `7`, 1 high, where the
    // definition stands in the scaled block.
    let ink = ink_inside(&scene, 12.6, 9.0, 15.4, 11.0).expect("the attribute's text");
    assert!(
        (ink[1] - 9.5).abs() < 0.05 && (ink[3] - 10.5).abs() < 0.1,
        "{ink:?}"
    );
    let seven = advance("7", 1.0);
    assert!(
        ink[0] >= 13.5 - NEAR && ink[2] <= 13.5 + seven + NEAR,
        "{ink:?}"
    );
    // The landing runs up to the content.
    assert!(has_segment(&scene, (10.0, 10.0), (12.0, 10.0)));
}

fn text_callout(
    doc: &mut CadDocument,
    edit: impl FnOnce(&mut crate::entities::MultiLeader),
) -> Scene {
    let mut leader = callout(
        MultiLeaderBuilder::new()
            .text("AB", Vector3::new(12.5, 11.0, 0.0))
            .text_height(2.0),
    );
    edit(&mut leader);
    doc.add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();
    compile(doc, &CompileOptions::default())
}

/// The baselines of a text callout's words: the distinct lowest points of
/// the strokes right of the landing, where the text stands.
fn text_lines(scene: &Scene) -> usize {
    let mut bottoms: Vec<f64> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.iter().all(|point| point.x > 12.4))
        .filter_map(|stroke| stroke.points.iter().map(|point| point.y).reduce(f64::min))
        .collect();
    bottoms.sort_by(f64::total_cmp);
    bottoms.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    bottoms.len()
}

#[test]
fn mleader_text_wraps_at_its_width_only_with_word_break() {
    // Three words far wider than the stored text width of 3: AutoCAD keeps
    // them on one line when the multileader's word break (DXF 295) is off,
    // and wraps them at the width when it is on.
    let long = |word_break: bool| {
        text_callout(&mut doc(), |leader| {
            leader.context.text_string = "AAAA BBBB CCCC".to_string();
            leader.context.text_width = 3.0;
            leader.context.word_break = word_break;
        })
    };
    assert_eq!(text_lines(&long(false)), 1, "word break off: one line");
    assert_eq!(text_lines(&long(true)), 3, "word break on: a word a line");
}

#[test]
fn mleader_frame_and_underline_follow_text_that_is_not_wrapped() {
    // Word break off: the text is one line whatever the stored width, and
    // what is drawn around it goes by that line, not by the width.
    let wide = "AAAA BBBB CCCC";
    let unwrapped = |leader: &mut crate::entities::MultiLeader| {
        leader.context.text_string = wide.to_string();
        leader.context.text_width = 3.0;
        leader.context.word_break = false;
    };
    // The frame: around one line 2 high that starts at 12.5, a landing gap
    // (0.5) outside it on every side. Wrapped at the width it would be
    // three lines high and a word wide.
    let scene = text_callout(&mut doc(), |leader| {
        unwrapped(leader);
        leader.text_frame = true;
    });
    let right = 12.5 + advance(wide, 2.0) + 0.5;
    let segments = || {
        scene
            .strokes
            .iter()
            .flat_map(|stroke| stroke.points.windows(2))
            .map(|pair| ((pair[0].x, pair[0].y), (pair[1].x, pair[1].y)))
    };
    let far_side = segments().any(|(a, b)| {
        (a.0 - right).abs() < 1e-6 && (b.0 - right).abs() < 1e-6 && ((a.1 - b.1).abs() - 3.0).abs() < 1e-6
    });
    assert!(far_side, "no frame side 3 high at {right}");
    let long_side = segments().any(|(a, b)| {
        (a.1 - b.1).abs() < 1e-6
            && (a.0.min(b.0) - 12.0).abs() < 1e-6
            && (a.0.max(b.0) - right).abs() < 1e-6
    });
    assert!(long_side, "no frame side from 12 to {right}");
    // The rule under the text runs to the far end of the line.
    let scene = text_callout(&mut doc(), |leader| {
        unwrapped(leader);
        leader.context.text_left_attachment = TextAttachmentType::BottomLine;
        leader.text_left_attachment = TextAttachmentType::BottomLine;
        leader.context.text_location = Vector3::new(12.5, 12.4, 0.0);
    });
    let end = 12.5 + advance(wide, 2.0);
    let reaches = scene.strokes.iter().any(|stroke| {
        stroke.points.windows(2).any(|pair| {
            (pair[0].y - pair[1].y).abs() < 1e-6
                && (pair[0].x.max(pair[1].x) - end).abs() < 0.05
                && pair[0].x.min(pair[1].x) <= 12.5 + 1e-6
        })
    });
    assert!(reaches, "no rule under the text out to {end}");
}

#[test]
fn mleader_text_frame_stands_the_landing_gap_off_the_text() {
    let scene = text_callout(&mut doc(), |leader| leader.text_frame = true);
    // Text 2 high from (12.5, 11) down: the frame is a landing gap (0.5)
    // outside it on every side.
    let right = 12.5 + advance("AB", 2.0) + 0.5;
    for (a, b) in [
        ((12.0, 11.5), (right, 11.5)),
        ((right, 11.5), (right, 8.5)),
        ((right, 8.5), (12.0, 8.5)),
        ((12.0, 8.5), (12.0, 11.5)),
    ] {
        assert!(
            has_segment(&scene, a, b),
            "no frame side from {a:?} to {b:?}"
        );
    }
    let plain = text_callout(&mut doc(), |_| {});
    assert!(!has_segment(&plain, (12.0, 8.5), (12.0, 11.5)));
}

#[test]
fn mleader_frame_comes_from_the_style_unless_the_entity_overrides_it() {
    let mut doc = doc();
    let mut style = MultiLeaderStyle::new("Framed");
    style.text_frame = true;
    let handle = doc.allocate_handle();
    style.handle = handle;
    doc.objects
        .insert(handle, ObjectType::MultiLeaderStyle(Box::new(style)));
    let scene = text_callout(&mut doc, |leader| {
        leader.style_handle = Some(handle);
        leader.text_frame = false;
    });
    assert!(
        has_segment(&scene, (12.0, 8.5), (12.0, 11.5)),
        "the style's frame"
    );
}

#[test]
fn mleader_underline_attachment_continues_the_landing_under_the_text() {
    let scene = text_callout(&mut doc(), |leader| {
        leader.context.text_left_attachment = TextAttachmentType::BottomLine;
        leader.text_left_attachment = TextAttachmentType::BottomLine;
        // The landing is level with the rule under the text, not its middle.
        leader.context.text_location = Vector3::new(12.5, 12.4, 0.0);
    });
    // From the landing's end, across the gap, to the far end of the text.
    let far = 12.5 + advance("AB", 2.0);
    assert!(has_segment(&scene, (12.0, 10.0), (far, 10.0)));
}

#[test]
fn spline_mleader_is_fitted_through_its_points() {
    let mut doc = doc();
    let mut leader = callout(
        MultiLeaderBuilder::new()
            .text("AB", Vector3::new(12.5, 11.0, 0.0))
            .text_height(2.0)
            .path_type(MultiLeaderPathType::Spline),
    );
    let line = &mut leader.context.leader_roots[0].lines[0];
    line.points = vec![Vector3::ZERO, Vector3::new(8.0, 2.0, 0.0)];
    line.path_type = MultiLeaderPathType::Spline;
    doc.add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    for (x, y) in [(8.0, 2.0), (10.0, 10.0)] {
        let off = distance_to_strokes(&scene, x, y);
        assert!(
            off < 0.05,
            "the leader misses its point at {x}, {y} by {off}"
        );
    }
    // A curve, not the polygon through the points.
    assert!(distance_to_strokes(&scene, 9.0, 6.0) > 0.05);
}

// ---------------------------------------------------------------------------
// TABLE without a `*T` block
// ---------------------------------------------------------------------------

fn sized_table() -> Table {
    let mut table = Table::new(Vector3::new(0.0, 20.0, 0.0), 2, 2);
    table.set_column_width(0, 10.0);
    table.set_column_width(1, 10.0);
    table.set_row_height(0, 6.0);
    table.set_row_height(1, 4.0);
    table
}

fn text_cell(value: &str, height: f64) -> TableCell {
    let mut cell = TableCell::text(value);
    let mut style = CellStyle::new();
    style.text_height = height;
    style.property_flags = CellStylePropertyFlags::TEXT_HEIGHT;
    cell.style = Some(style);
    cell
}

#[test]
fn table_without_a_block_draws_merged_cells_and_stored_text_heights() {
    let mut doc = doc();
    let mut table = sized_table();
    table.rows[0].cells[0] = text_cell("T", 3.0);
    for (column, value) in ["A", "B"].into_iter().enumerate() {
        // Top centre, as the data rows of the Standard table style are.
        let mut cell = text_cell(value, 1.0);
        let style = cell.style.as_mut().unwrap();
        style.alignment = 2;
        style.property_flags |= CellStylePropertyFlags::ALIGNMENT;
        table.rows[1].cells[column] = cell;
    }
    table.merge_cells(CellRange::new(0, 0, 0, 1));
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    assert!(scene.fallbacks.is_empty());
    // The outline, the line under the title and the line between the two
    // data cells; nothing through the merged title.
    for (x, y) in [
        (5.0, 20.0),
        (15.0, 20.0),
        (0.0, 17.0),
        (0.0, 12.0),
        (20.0, 17.0),
        (20.0, 12.0),
        (5.0, 10.0),
        (15.0, 10.0),
        (5.0, 14.0),
        (15.0, 14.0),
        (10.0, 12.0),
        (10.0, 13.9),
    ] {
        assert!(
            distance_to_strokes(&scene, x, y) < NEAR,
            "no border at {x}, {y}"
        );
    }
    let title = ink_inside(&scene, 0.0, 14.0, 20.0, 20.0).expect("the title's text");
    // Middle centre of the merged area, 3 high.
    assert!((title[3] - title[1] - 3.0).abs() < 0.1, "{title:?}");
    assert!(
        ((title[0] + title[2]) / 2.0 - 10.0).abs() < 0.1,
        "{title:?}"
    );
    assert!(
        ((title[1] + title[3]) / 2.0 - 17.0).abs() < 0.1,
        "{title:?}"
    );
    assert!(
        title[0] > 8.0 && title[2] < 12.0,
        "a line runs through the title: {title:?}"
    );
    // Data cells: top centre, the cell margin (0.06) under the border.
    let data = ink_inside(&scene, 0.0, 10.0, 10.0, 14.0).expect("the first data cell's text");
    assert!((data[3] - data[1] - 1.0).abs() < 0.05, "{data:?}");
    assert!((data[3] - (14.0 - 0.06)).abs() < 0.05, "{data:?}");
    assert!(((data[0] + data[2]) / 2.0 - 5.0).abs() < 0.1, "{data:?}");
}

#[test]
fn table_cell_fill_alignment_and_hidden_border_follow_the_cell() {
    let mut doc = doc();
    let mut table = sized_table();
    let mut cell = TableCell::text("A");
    let mut style = CellStyle::new();
    style.text_height = 1.0;
    style.background_color = Color::RED;
    style.fill_enabled = true;
    style.alignment = 9;
    style.content_color = Color::BLUE;
    style.property_flags = CellStylePropertyFlags::TEXT_HEIGHT
        | CellStylePropertyFlags::BACKGROUND_COLOR
        | CellStylePropertyFlags::ALIGNMENT
        | CellStylePropertyFlags::CONTENT_COLOR;
    style.right_border.invisible = true;
    style.applied_border_edges = crate::entities::CellEdgeFlags::RIGHT;
    cell.style = Some(style);
    table.rows[1].cells[0] = cell;
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    // The background fill of the one cell.
    let red: Vec<_> = scene
        .fills
        .iter()
        .filter(|f| f.style.rgb == [255, 0, 0])
        .collect();
    assert!(
        red.iter().any(|fill| covered(fill, 5.0, 12.0)),
        "no cell fill"
    );
    assert!(!red.iter().any(|fill| covered(fill, 15.0, 12.0)));
    assert!(!red.iter().any(|fill| covered(fill, 5.0, 17.0)));
    // Bottom right, a margin inside the cell, in the cell's content colour.
    let ink = ink_inside(&scene, 0.0, 10.0, 10.0, 14.0).expect("the cell's text");
    assert!((ink[1] - 10.06).abs() < 0.05, "{ink:?}");
    assert!(
        (ink[2] - 9.94).abs() < 0.2 && ink[2] <= 9.94 + NEAR,
        "{ink:?}"
    );
    assert!(scene.strokes.iter().any(|s| s.style.rgb == [0, 0, 255]));
    // Its right border is hidden; the rest of that grid line is not.
    assert!(distance_to_strokes(&scene, 10.0, 12.0) > 0.05);
    assert!(distance_to_strokes(&scene, 10.0, 17.0) < NEAR);
}

#[test]
fn table_block_cell_is_scaled_to_fit() {
    let mut doc = doc();
    let mut record = BlockRecord::new("SYMBOL");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    let mut circle = Circle::from_coords(0.0, 0.0, 0.0, 5.0);
    circle.common.owner_handle = block;
    doc.add_entity(EntityType::Circle(circle)).unwrap();

    let mut table = sized_table();
    let mut cell = TableCell::block(block);
    cell.auto_fit = true;
    table.rows[1].cells[1] = cell;
    doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    let scene = compile(&doc, &CompileOptions::default());
    // A circle 10 across in a cell 4 high with margins of 0.06: scaled to
    // 3.88 across, in the middle of the cell.
    let radius = (4.0 - 0.12) / 2.0;
    let fitted = scene.strokes.iter().any(|stroke| {
        stroke.points.len() > 8
            && stroke
                .points
                .iter()
                .all(|p| ((p.x - 15.0).hypot(p.y - 12.0) - radius).abs() < 0.02)
    });
    assert!(fitted, "the block is not fitted to its cell");
}

// ---------------------------------------------------------------------------
// DIMENSION without a `*D` block
// ---------------------------------------------------------------------------

fn dimension_style(doc: &mut CadDocument) {
    let style = standard_dimstyle(doc);
    style.dimscale = 1.0;
    style.dimasz = 1.0;
    style.dimtxt = 1.0;
    style.dimgap = 0.25;
    style.dimdec = 2;
    style.dimadec = 0;
    style.dimtad = 0;
    style.dimtih = false;
    style.dimtoh = false;
    style.dimcen = 0.0;
    style.dimtofl = false;
    style.dimzin = 0;
    style.dimazin = 0;
    style.dimlunit = 2;
    style.dimpost = String::new();
}

/// How many strokes the text `value` draws in the stroke font.
fn glyph_strokes(value: &str) -> usize {
    text_strokes(value).len()
}

#[test]
fn radius_dimension_without_a_block_has_its_arrow_and_prefix() {
    let mut doc = doc();
    dimension_style(&mut doc);
    let mut dimension = DimensionRadius::new(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0));
    // Text outside the arc, on the side of the point picked on it.
    dimension.base.text_middle_point = Vector3::new(15.0, 0.0, 0.0);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Radius(
        dimension,
    ))))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    assert!(!scene.fallback_kinds().contains(&"Dimension"));
    // The arrowhead touches the arc from outside, DIMASZ long.
    let corners: Vec<Vector3> = scene
        .fills
        .iter()
        .flat_map(|f| f.triangles.clone())
        .collect();
    for (x, y) in [(10.0, 0.0), (11.0, 1.0 / 6.0), (11.0, -1.0 / 6.0)] {
        assert!(
            corners.iter().any(|p| at(*p, x, y)),
            "no arrow corner at {x}, {y}"
        );
    }
    // The leader, then `R10.00` two arrows and a gap past the arc.
    assert!(has_segment(&scene, (11.0, 0.0), (12.0, 0.0)));
    let text: Vec<_> = scene
        .strokes
        .iter()
        .filter(|stroke| stroke.points.iter().all(|p| p.x > 12.2))
        .collect();
    assert_eq!(text.len(), glyph_strokes("R10.00"));
    assert!(
        distance_to_strokes(&scene, 5.0, 0.0) > 0.4,
        "a line runs to the centre"
    );
}

#[test]
fn angular_dimension_without_a_block_has_its_arc_and_arrows() {
    let mut doc = doc();
    dimension_style(&mut doc);
    let mut dimension = DimensionAngular3Pt::new(
        Vector3::ZERO,
        Vector3::new(5.0, 0.0, 0.0),
        Vector3::new(0.0, 5.0, 0.0),
    );
    let diagonal = std::f64::consts::FRAC_1_SQRT_2 * 10.0;
    dimension.definition_point = Vector3::new(diagonal, diagonal, 0.0);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Angular3Pt(
        dimension,
    ))))
    .unwrap();
    let scene = compile(&doc, &CompileOptions::default());
    // The dimension arc, radius 10 about the vertex, between the two sides.
    for degrees in [10.0_f64, 30.0, 60.0, 80.0] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let off = distance_to_strokes(&scene, 10.0 * cos, 10.0 * sin);
        assert!(off < 0.02, "no arc at {degrees} degrees ({off} away)");
    }
    // An arrowhead at each end of it, and the extension lines out to it.
    let corners: Vec<Vector3> = scene
        .fills
        .iter()
        .flat_map(|f| f.triangles.clone())
        .collect();
    assert!(
        corners.iter().any(|p| at(*p, 10.0, 0.0)),
        "no arrow on the first side"
    );
    assert!(
        corners.iter().any(|p| at(*p, 0.0, 10.0)),
        "no arrow on the second side"
    );
    assert!(distance_to_strokes(&scene, 8.0, 0.0) < NEAR);
    assert!(distance_to_strokes(&scene, 0.0, 8.0) < NEAR);
    assert!(
        distance_to_strokes(&scene, 2.0, 0.0) > 0.4,
        "a line runs to the vertex"
    );
}
