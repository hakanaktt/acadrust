//! `CompileOptions::max_vertices` stops a compile that would otherwise grow
//! without bound (WebAssembly callers have a few GiB at most) and says so with
//! one skipped entry, instead of materializing everything first.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Insert, Line};
use acadrust::render::{compile, CompileOptions, VERTEX_BUDGET_EXCEEDED};
use acadrust::tables::{BlockRecord, TableEntry};
use acadrust::types::Vector3;
use acadrust::CadDocument;

fn vertices(scene: &acadrust::render::Scene) -> usize {
    scene.strokes.iter().map(|s| s.points.len()).sum::<usize>()
        + scene.fills.iter().map(|f| f.triangles.len()).sum::<usize>()
}

fn lines(count: usize) -> CadDocument {
    let mut doc = CadDocument::new();
    for i in 0..count {
        let y = i as f64;
        doc.add_entity(EntityType::Line(Line::from_coords(
            0.0, y, 0.0, 1.0, y, 0.0,
        )))
        .unwrap();
    }
    doc
}

#[test]
fn no_budget_compiles_everything() {
    let scene = compile(&lines(1_000), &CompileOptions::default());
    assert_eq!(vertices(&scene), 2_000);
    assert!(scene.skipped.is_empty());
}

#[test]
fn budget_stops_the_compile_and_reports_it_once() {
    let options = CompileOptions {
        max_vertices: Some(100),
        ..CompileOptions::default()
    };
    let scene = compile(&lines(1_000), &options);
    // Checked before each entity: at most one entity past the budget.
    assert!(
        vertices(&scene) > 100 && vertices(&scene) <= 102,
        "{}",
        vertices(&scene)
    );
    let over: Vec<_> = scene
        .skipped
        .iter()
        .filter(|s| s.reason == VERTEX_BUDGET_EXCEEDED)
        .collect();
    assert_eq!(over.len(), 1);
    assert_eq!(scene.skipped.len(), 1);
}

#[test]
fn budget_also_stops_inside_a_large_insert() {
    // One insert of a block of 1000 lines: the check runs per nested entity,
    // so a single top-level entity cannot carry the whole block past it.
    let mut doc = CadDocument::new();
    let mut record = BlockRecord::new("MANY");
    let owner = doc.allocate_handle();
    record.set_handle(owner);
    doc.block_records.add(record).unwrap();
    for i in 0..1_000 {
        let y = i as f64;
        let mut line = Line::from_coords(0.0, y, 0.0, 1.0, y, 0.0);
        line.common.owner_handle = owner;
        doc.add_entity(EntityType::Line(line)).unwrap();
    }
    doc.add_entity(EntityType::Insert(Box::new(Insert::new("MANY", Vector3::ZERO))))
        .unwrap();
    let options = CompileOptions {
        max_vertices: Some(100),
        ..CompileOptions::default()
    };
    let scene = compile(&doc, &options);
    assert!(vertices(&scene) <= 102, "{}", vertices(&scene));
    assert_eq!(
        scene
            .skipped
            .iter()
            .filter(|s| s.reason == VERTEX_BUDGET_EXCEEDED)
            .count(),
        1
    );
}
