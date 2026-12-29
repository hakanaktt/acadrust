//! Family 5 — TIN surfaces: the write-audit pilot formalized and extended
//! to the definitions, operation by operation, and to the snapshot
//! semantics (civil-write.md §3c). READY: bit-exact assertions on the
//! triangulation and field-exact ones on the definitions.
//!
//! A definition's GUID is regenerated on every write (the record stores a
//! fresh identifier), so the tests compare operations, texts and sources
//! but not `TinDefinition::id`; they assert only that it reads back as 16
//! bytes.
#![cfg(feature = "civil")]

#[path = "rt_data/mod.rs"]
mod rt_data;

use acadrust::classes::aec::civil::{add_cogo_point, add_empty_tin_surface, add_point_group, add_tin_surface, add_tin_surface_boundary, add_tin_surface_breakline, add_tin_surface_edit, add_tin_surface_point_file, add_tin_surface_with, TinBoundaryType, TinBreaklineType, TinDefinition, TinLines, TinOperation};
use acadrust::entities::{EntityType, LwPolyline, LwVertex};
use acadrust::types::{Handle, Vector2, Vector3};
use acadrust::CadDocument;

/// The codec builds no surfaces: the tests' engine (see `support/surface_engine.rs`).
mod engine_support {
    pub use acadrust::classes::aec::civil::{GridNodes, MergeKeep, Overlay, SurfaceEngine, TinBoundaryType, TinCrossingElevation, TinDefinition, TinOperation, Triangulation};
    pub use acadrust::types::{Vector2, Vector3};
    pub mod engine {
        use super::*;
        include!("support/surface_engine.rs");
    }
}

fn surface_engine() {
    acadrust::classes::aec::civil::set_surface_engine(&engine_support::engine::TEST_ENGINE);
}

fn pts3() -> Vec<Vector3> {
    vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 1.0), Vector3::new(0.0, 10.0, 2.0)]
}

#[test]
fn the_pilot_surface_reads_back_bit_exact() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    let pts = vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(100.0, 0.0, 10.0),
        Vector3::new(100.0, 100.0, 20.0),
        Vector3::new(0.0, 100.0, 5.0),
        Vector3::new(37.5, 62.5, 12.25),
    ];
    add_tin_surface(&mut doc, "S", &pts, None).unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let data = rt_data::rt_data_entities(&back, "AECC_TIN_SURFACE").into_iter().next().unwrap().1;
    let tin = data.tin_surface().expect("the triangulation reads back");
    // The five points plus the four corner vertices.
    assert_eq!(tin.vertices.len(), 9);
    for p in &pts {
        assert!(tin.vertices.iter().any(|v| v.position == *p), "point {p:?} bit-exact among the vertices");
    }
    // Every data point is a real vertex (flag 0x80), corners 0x8440.
    let data_flags: Vec<i32> = tin.vertices.iter().filter(|v| v.flags & 0x80 != 0).map(|v| v.flags).collect();
    assert_eq!(data_flags.len(), 5);
    assert_eq!(tin.corners.len(), 4);
    // The pilot's visible-triangle set, by vertex index: the triangles
    // that touch a corner are hidden.
    let visible: Vec<[u32; 3]> = tin.triangles.iter().filter(|t| t.is_visible()).map(|t| t.vertices).collect();
    assert_eq!(visible, vec![[4, 5, 8], [5, 6, 8], [6, 7, 8], [7, 4, 8]]);

    // The one definition adds the points; the surface is not marked to
    // follow its sources.
    let (defs, auto_rebuild) = data.tin_definitions().expect("definitions read back");
    assert!(!auto_rebuild);
    assert_eq!(defs.len(), 1);
    assert_eq!(defs[0].operation, TinOperation::AddPoints(pts));
    assert!(defs[0].texts.is_empty());
    assert!(defs[0].sources.is_empty());
    assert_eq!(defs[0].id.len(), 16);
}

#[test]
fn definitions_survive_operation_by_operation() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    // A 5x5 grid of points, a breakline across it, an outer boundary
    // around everything, an added vertex, an elevation edit, a raise.
    let grid: Vec<Vector3> = (0..5)
        .flat_map(|i| (0..5).map(move |j| Vector3::new(i as f64 * 25.0, j as f64 * 25.0, 10.0 + i as f64 + j as f64)))
        .collect();
    let lines = |pl: Vec<Vector3>| TinLines { objects: 0, polylines: vec![pl], mid_ordinate: 1.5, maximum_distance: 2.0, weeding_distance: 0.25, weeding_angle: 0.1 };
    let definitions = vec![
        TinDefinition { operation: TinOperation::AddPoints(grid.clone()), id: [0; 16], texts: vec![], sources: vec![] },
        TinDefinition {
            operation: TinOperation::Breaklines(TinBreaklineType::Standard, lines(vec![Vector3::new(0.0, 50.0, 12.0), Vector3::new(100.0, 50.0, 14.0)])),
            id: [0; 16],
            texts: vec!["BL1".into()],
            sources: vec![],
        },
        TinDefinition {
            operation: TinOperation::Boundary {
                boundary_type: TinBoundaryType::Outer,
                non_destructive: false,
                lines: lines(vec![Vector3::new(-10.0, -10.0, 0.0), Vector3::new(110.0, -10.0, 0.0), Vector3::new(110.0, 110.0, 0.0), Vector3::new(-10.0, 110.0, 0.0), Vector3::new(-10.0, -10.0, 0.0)]),
            },
            id: [0; 16],
            texts: vec!["BND".into()],
            sources: vec![],
        },
        TinDefinition { operation: TinOperation::AddVertex(Vector3::new(50.0, 75.0, 33.0)), id: [0; 16], texts: vec![], sources: vec![] },
        TinDefinition { operation: TinOperation::Raise(5.0), id: [0; 16], texts: vec![], sources: vec![] },
        TinDefinition { operation: TinOperation::VertexElevation(Vector3::new(0.0, 0.0, 99.5)), id: [0; 16], texts: vec![], sources: vec![] },
    ];
    add_tin_surface_with(&mut doc, "S", &definitions, true, None).unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let data = rt_data::rt_data_entities(&back, "AECC_TIN_SURFACE").into_iter().next().unwrap().1;
    let (defs, auto_rebuild) = data.tin_definitions().expect("definitions read back");
    assert!(auto_rebuild, "the auto-rebuild flag reads back");
    assert_eq!(defs.len(), 6, "one definition per operation");
    for (got, want) in defs.iter().zip(&definitions) {
        assert_eq!(got.operation, want.operation, "operation in order");
        assert_eq!(got.texts, want.texts, "texts in order");
        assert_eq!(got.sources, want.sources);
        assert_eq!(got.id.len(), 16);
    }
    // The breakline's line parameters survive with the bounds as written.
    match &defs[1].operation {
        TinOperation::Breaklines(kind, l) => {
            assert_eq!(kind, &TinBreaklineType::Standard);
            assert_eq!(l.objects, 0);
            assert_eq!(l.polylines, vec![vec![Vector3::new(0.0, 50.0, 12.0), Vector3::new(100.0, 50.0, 14.0)]]);
            assert_eq!(l.mid_ordinate, 1.5);
            assert_eq!(l.maximum_distance, 2.0);
            assert_eq!(l.weeding_distance, 0.25);
            assert_eq!(l.weeding_angle, 0.1);
        }
        other => panic!("definition 2 is {other:?}"),
    }
    match &defs[2].operation {
        TinOperation::Boundary { boundary_type, non_destructive, lines } => {
            assert_eq!(boundary_type, &TinBoundaryType::Outer);
            assert!(!non_destructive);
            assert_eq!(lines.polylines.len(), 1);
        }
        other => panic!("definition 3 is {other:?}"),
    }
}

#[test]
fn the_snapshot_keeps_the_triangulation_before_it() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    let pts = pts3();
    // Definitions after the snapshot raise the surface, not the snapshot.
    let definitions = vec![
        TinDefinition { operation: TinOperation::AddPoints(pts.clone()), id: [0; 16], texts: vec![], sources: vec![] },
        TinDefinition { operation: TinOperation::Kind40(0), id: [0; 16], texts: vec![], sources: vec![] },
        TinDefinition { operation: TinOperation::Raise(5.0), id: [0; 16], texts: vec![], sources: vec![] },
    ];
    add_tin_surface_with(&mut doc, "S", &definitions, false, None).unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let data = rt_data::rt_data_entities(&back, "AECC_TIN_SURFACE").into_iter().next().unwrap().1;
    let (defs, auto_rebuild) = data.tin_definitions().unwrap();
    assert!(!auto_rebuild);
    assert_eq!(defs.len(), 3);
    assert_eq!(defs[1].operation, TinOperation::Kind40(0));

    // The surface has the raise; the snapshot keeps the elevation the
    // definitions before it built. Positions bit-exact.
    let tin = data.tin_surface().unwrap();
    for p in &pts {
        assert!(tin.vertices.iter().any(|v| v.position.x == p.x && v.position.y == p.y && v.position.z == p.z + 5.0));
    }
    let snapshot = data.tin_snapshot().expect("the snapshot reads back");
    for p in &pts {
        assert!(snapshot.vertices.iter().any(|v| v.position == *p), "snapshot point {p:?} bit-exact, unraised");
    }
    // Same triangles in both.
    let tri = |t: &acadrust::classes::aec::civil::TinSurface| t.triangles.iter().map(|t| t.vertices).collect::<Vec<_>>();
    assert_eq!(tri(&tin), tri(&snapshot));
}

/// The name reads back from this crate's records too: right after the
/// definitions' texts, where the application keeps the created-by name.
#[test]
fn the_surface_name_reads_back() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    // An empty surface (no definitions) keeps its name at the third text.
    add_tin_surface(&mut doc, "Shell", &[], None).unwrap();
    // A surface with a definition's name keeps its own after it.
    let pts = pts3();
    let definitions = vec![
        TinDefinition { operation: TinOperation::AddPoints(pts.clone()), id: [0; 16], texts: vec![], sources: vec![] },
        TinDefinition {
            operation: TinOperation::Breaklines(TinBreaklineType::Standard, TinLines { objects: 0, polylines: vec![vec![Vector3::new(0.0, 50.0, 12.0), Vector3::new(100.0, 50.0, 14.0)]], mid_ordinate: 1.0, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 }),
            id: [0; 16],
            texts: vec!["Group (1)".to_string()],
            sources: vec![],
        },
    ];
    add_tin_surface_with(&mut doc, "Built", &definitions, false, None).unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let named: Vec<Option<String>> = rt_data::rt_data_entities(&back, "AECC_TIN_SURFACE")
        .into_iter()
        .map(|(_, data)| data.surface_name())
        .collect();
    assert_eq!(named.len(), 2);
    assert!(named.contains(&Some("Shell".to_string())) && named.contains(&Some("Built".to_string())));
}

// The surface-editor edits (an update of an existing surface's
// definitions), recorded from Civil 3D 2027: a surface built from a point
// group, then a boundary, a breakline and a point file added to it — each
// operation appended, the earlier ones unchanged, the mesh rebuilt.


/// The capture's 4 x 4 point grid (100 m spacing, z 100 + 1.5 i + 2.5 j),
/// its group "TINPTS" and the surface "TINUPD" built from the group; the
/// group's handle comes back.
fn captured_surface(doc: &mut CadDocument) -> (Handle, Handle) {
    let mut numbers = Vec::new();
    for i in 0..4u32 {
        for j in 0..4u32 {
            let n = 16 * i + j + 1;
            add_cogo_point(&mut *doc, Some(n), Vector3::new(i as f64 * 100.0, j as f64 * 100.0, 100.0 + i as f64 * 1.5 + j as f64 * 2.5), Some("TINUPD"), None, None).unwrap();
            numbers.push(n);
        }
    }
    let group = add_point_group(doc, "TINPTS", None, &numbers).unwrap();
    let definitions = vec![TinDefinition { operation: TinOperation::PointGroup, id: [0; 16], texts: vec!["TINPTS".into()], sources: vec![group.value()] }];
    let surface = add_tin_surface_with(doc, "TINUPD", &definitions, false, None).unwrap();
    (surface, group)
}

fn polyline(doc: &mut CadDocument, points: &[(f64, f64)], closed: bool) -> Handle {
    let mut line = LwPolyline::new();
    line.is_closed = closed;
    for (x, y) in points {
        line.vertices.push(LwVertex::from_coords(*x, *y));
    }
    doc.add_entity(EntityType::LwPolyline(line)).expect("add polyline")
}

fn surface_of(doc: &CadDocument) -> (Handle, Vec<TinDefinition>, acadrust::classes::aec::civil::TinSurface) {
    let (handle, data) = rt_data::rt_data_entities(doc, "AECC_TIN_SURFACE").into_iter().next().expect("one surface");
    let (defs, _) = data.tin_definitions().expect("definitions read back");
    (handle, defs, data.tin_surface().expect("mesh reads back"))
}

#[test]
fn an_added_boundary_is_recorded() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    let (surface, group) = captured_surface(&mut doc);
    let box_handle = polyline(&mut doc, &[(50.0, 50.0), (250.0, 50.0), (250.0, 250.0), (50.0, 250.0)], true);
    add_tin_surface_boundary(&mut doc, surface, TinBoundaryType::Outer, false, &[box_handle], 1.0, "Boundary1").unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let (read_surface, defs, _) = surface_of(&back);
    // the record keeps its handle; both operations read back in order,
    // the point group untouched (identifier aside, which is fresh anyway)
    assert_eq!(read_surface, surface);
    assert_eq!(defs.len(), 2);
    assert_eq!(defs[0].operation, TinOperation::PointGroup);
    assert_eq!(defs[0].texts, vec!["TINPTS".to_string()]);
    assert_eq!(defs[0].sources, vec![group.value()]);
    assert_eq!(defs[1].operation, TinOperation::Boundary { boundary_type: TinBoundaryType::Outer, non_destructive: false, lines: TinLines { objects: 1, polylines: vec![], mid_ordinate: 1.0, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 } });
    assert_eq!(defs[1].texts, vec!["Boundary1".to_string()]);
    assert_eq!(defs[1].sources, vec![box_handle.value()]);
}

#[test]
fn a_breakline_edit_after_a_boundary() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    let (surface, _) = captured_surface(&mut doc);
    let box_handle = polyline(&mut doc, &[(50.0, 50.0), (250.0, 50.0), (250.0, 250.0), (50.0, 250.0)], true);
    add_tin_surface_boundary(&mut doc, surface, TinBoundaryType::Outer, false, &[box_handle], 1.0, "Boundary1").unwrap();
    let break_handle = polyline(&mut doc, &[(0.0, 150.0), (150.0, 150.0), (300.0, 150.0)], false);
    add_tin_surface_breakline(&mut doc, surface, TinBreaklineType::Standard, &[break_handle], 1.0, 0.0, 0.0, 0.0, "Breakline set1").unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let (_, defs, tin) = surface_of(&back);
    assert_eq!(defs.len(), 3);
    assert_eq!(defs[2].operation, TinOperation::Breaklines(TinBreaklineType::Standard, TinLines { objects: 1, polylines: vec![], mid_ordinate: 1.0, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 }));
    assert_eq!(defs[2].texts, vec!["Breakline set1".to_string()]);
    assert_eq!(defs[2].sources, vec![break_handle.value()]);
    // the breakline's three stations joined the mesh at elevation 0
    // (the polyline's elevation), bit-exact
    assert_eq!(tin.vertices.len(), 23);
    for x in [0.0, 150.0, 300.0] {
        assert!(tin.vertices.iter().any(|v| v.position == Vector3::new(x, 150.0, 0.0)), "breakline station {x} in the mesh");
    }
}

#[test]
fn point_edits_are_recorded_and_built() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    let (surface, _) = captured_surface(&mut doc);
    add_tin_surface_edit(&mut doc, surface, TinOperation::AddVertex(Vector3::new(150.0, 150.0, 140.0))).unwrap();
    add_tin_surface_edit(&mut doc, surface, TinOperation::DeleteVertex(Vector2::new(300.0, 300.0))).unwrap();
    add_tin_surface_edit(&mut doc, surface, TinOperation::Raise(2.0)).unwrap();
    assert!(add_tin_surface_edit(&mut doc, surface, TinOperation::PasteSurface).is_err());
    assert!(add_tin_surface_edit(&mut doc, surface, TinOperation::Raise(f64::NAN)).is_err());
    // A copy keeps its triangles as a snapshot: an edit builds on them.
    let mut other = rt_data::rt_data_drawing();
    captured_surface(&mut other);
    let source = surface_of(&other).2;
    let props = acadrust::classes::aec::civil::SurfaceProperties { name: "COPY".into(), description: String::new(), style: None, layer: None };
    let copy = acadrust::classes::aec::civil::add_tin_surface_copy(&mut other, &props, &source).unwrap();
    add_tin_surface_edit(&mut other, copy, TinOperation::Raise(1.0)).unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let (_, defs, tin) = surface_of(&back);
    let ops: Vec<_> = defs.iter().skip(1).map(|d| d.operation.clone()).collect();
    assert_eq!(ops, [TinOperation::AddVertex(Vector3::new(150.0, 150.0, 140.0)), TinOperation::DeleteVertex(Vector2::new(300.0, 300.0)), TinOperation::Raise(2.0)]);
    assert!(defs.iter().all(|d| d.texts.is_empty() || d.operation == TinOperation::PointGroup));
    // the added point (raised), the deleted corner gone
    assert!(tin.vertices.iter().any(|v| v.position == Vector3::new(150.0, 150.0, 142.0)));
    assert!(!tin.vertices.iter().any(|v| v.position.x == 300.0 && v.position.y == 300.0));
}

#[test]
fn a_point_file_edit() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    let (surface, _) = captured_surface(&mut doc);
    // No point-file-format writer exists, so the source stands in as any
    // object of the drawing does (the application links the format
    // object; this writer records the reference without reading it).
    let format = add_point_group(&mut doc, "PNEZD (comma delimited)", None, &[1]).unwrap();
    let points = [
        Vector3::new(10.0, 10.0, 105.0),
        Vector3::new(110.0, 10.0, 106.5),
        Vector3::new(210.0, 10.0, 108.0),
        Vector3::new(60.0, 110.0, 107.0),
        Vector3::new(160.0, 110.0, 108.5),
    ];
    // the capture's FILETIME (2026-12-07) and PNEZD options (all off)
    let file_time: u64 = 134411462885241708;
    add_tin_surface_point_file(&mut doc, surface, r"C:\Temp\tinupd\pf.txt", format, &points, file_time, 0).unwrap();

    let back = rt_data::rt_data_roundtrip(&doc);
    let (_, defs, tin) = surface_of(&back);
    assert_eq!(defs.len(), 2);
    assert_eq!(defs[1].operation, TinOperation::PointFile { file_time, options: 0 });
    assert_eq!(defs[1].texts, vec![r"C:\Temp\tinupd\pf.txt".to_string()]);
    assert_eq!(defs[1].sources, vec![format.value()]);
    // the file's points are in the rebuilt mesh (bit-exact), though the
    // recorded operation stores only the file reference
    for p in &points {
        assert!(tin.vertices.iter().any(|v| &v.position == p), "point file point {p:?} in the mesh");
    }
}

#[test]
fn the_edit_refusals() {
    surface_engine();
    let mut doc = rt_data::rt_data_drawing();
    let (surface, _) = captured_surface(&mut doc);
    // not a surface, and a handle nothing was added at
    let stray = polyline(&mut doc, &[(0.0, 0.0), (10.0, 0.0)], false);
    assert!(add_tin_surface_boundary(&mut doc, stray, TinBoundaryType::Outer, false, &[stray], 1.0, "B").is_err());
    assert!(add_tin_surface_boundary(&mut doc, Handle::new(0xFFFFFF), TinBoundaryType::Outer, false, &[stray], 1.0, "B").is_err());
    // bad inputs
    assert!(add_tin_surface_boundary(&mut doc, surface, TinBoundaryType::Outer, false, &[], 1.0, "B").is_err());
    assert!(add_tin_surface_boundary(&mut doc, surface, TinBoundaryType::Outer, false, &[stray], -1.0, "B").is_err());
    assert!(add_tin_surface_boundary(&mut doc, surface, TinBoundaryType::Outer, false, &[stray], 1.0, "").is_err());
    assert!(add_tin_surface_point_file(&mut doc, surface, "p.txt", Handle::new(0xC4D), &[], 0, 0).is_err());
    assert!(add_tin_surface_point_file(&mut doc, surface, "p.txt", Handle::new(0xC4D), &[Vector3::new(1.0, 2.0, 3.0)], 0, 8).is_err());
    assert!(add_tin_surface_breakline(&mut doc, surface, TinBreaklineType::Standard, &[stray], 1.0, 0.0, 0.0, -0.5, "B").is_err());
    // the boundary's source must be a line, polyline or feature line
    let mut text = acadrust::entities::Text::new();
    text.value = "not a line".into();
    let text = doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    assert!(add_tin_surface_boundary(&mut doc, surface, TinBoundaryType::Outer, false, &[text], 1.0, "B").is_err());
    // the shell (a surface without a definitions block) is not updated
    let shell = add_empty_tin_surface(&mut doc, "Shell", None).unwrap();
    assert!(add_tin_surface_boundary(&mut doc, shell, TinBoundaryType::Outer, false, &[stray], 1.0, "B").is_err());
}

/// Past 31 definitions the head packs the count in another way. The lines of
/// a detached surface are kept as objects without a source.
#[test]
fn more_than_31_definitions_read_back_and_rebuild() {
    surface_engine();
    let line = |y: f64, z: f64| vec![Vector3::new(1.0, y, z), Vector3::new(99.0, y, z + 1.0)];
    let mut definitions = vec![TinDefinition {
        operation: TinOperation::AddPoints(vec![
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(100.0, 0.0, 1.0),
            Vector3::new(100.0, 100.0, 2.0),
            Vector3::new(0.0, 100.0, 3.0),
        ]),
        id: [0; 16],
        texts: vec![],
        sources: vec![],
    }];
    for total in [31, 32, 33, 64, 154] {
        while definitions.len() < total {
            let k = definitions.len();
            // Every other line as a detached surface keeps it.
            let detached = k % 2 == 0;
            let kept = TinLines { objects: u32::from(detached), polylines: vec![line(k as f64 * 0.5 + 1.0, k as f64)], mid_ordinate: 1.0, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 };
            definitions.push(TinDefinition {
                operation: TinOperation::Breaklines(TinBreaklineType::Standard, kept),
                id: [0; 16],
                texts: vec![format!("L{k}")],
                sources: if detached { vec![0] } else { vec![] },
            });
        }
        let mut doc = rt_data::rt_data_drawing();
        let surface = add_tin_surface_with(&mut doc, "S", &definitions, true, None).unwrap();
        let back = rt_data::rt_data_roundtrip(&doc);
        let data = rt_data::rt_data_entities(&back, "AECC_TIN_SURFACE").into_iter().next().unwrap().1;
        let (read, _) = data.tin_definitions().expect("definitions read back");
        assert_eq!(read.len(), total);
        for (got, want) in read.iter().zip(&definitions) {
            assert_eq!((&got.operation, &got.texts, &got.sources), (&want.operation, &want.texts, &want.sources));
        }
        // One more is brought in, and the lines without a source stay.
        let last = polyline(&mut doc, &[(1.0, 98.0), (99.0, 98.0)], false);
        add_tin_surface_breakline(&mut doc, surface, TinBreaklineType::Standard, &[last], 1.0, 0.0, 0.0, 0.0, "one more").unwrap();
        let (_, read, tin) = surface_of(&rt_data::rt_data_roundtrip(&doc));
        assert_eq!(read.len(), total + 1);
        for p in definitions.iter().flat_map(|d| match &d.operation {
            TinOperation::Breaklines(_, l) => l.polylines.concat(),
            _ => Vec::new(),
        }) {
            assert!(tin.vertices.iter().any(|v| v.position == p), "{total}: {p:?} is in the mesh");
        }
    }
}
