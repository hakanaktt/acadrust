//! Drawing a block asks for its draw order table. A block without one must not
//! cost a search through every object of the drawing, each time it is drawn.
#![cfg(feature = "render")]

use std::time::{Duration, Instant};

use acadrust::entities::{EntityType, Insert, Line};
use acadrust::objects::{ImageDefinition, ObjectType};
use acadrust::render::{compile, CompileOptions};
use acadrust::tables::BlockRecord;
use acadrust::types::Vector3;
use acadrust::CadDocument;

const INSERTS: usize = 3_000;

/// A one line block inserted [`INSERTS`] times, in a drawing that also holds
/// `objects` unrelated objects.
fn drawing(objects: usize) -> CadDocument {
    let mut doc = CadDocument::new();
    let mut record = BlockRecord::new("MARK");
    record.handle = doc.allocate_handle();
    let block = record.handle;
    doc.block_records.add(record).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    line.common.owner_handle = block;
    doc.add_entity(EntityType::Line(line)).unwrap();
    for i in 0..INSERTS {
        let insert = Insert::new("MARK", Vector3::new(i as f64, 0.0, 0.0));
        doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    }
    for _ in 0..objects {
        let mut object = ImageDefinition::with_dimensions("photo.png", 8, 8);
        object.handle = doc.allocate_handle();
        doc.objects
            .insert(object.handle, ObjectType::ImageDefinition(object));
    }
    doc
}

fn time_to_compile(doc: &CadDocument) -> Duration {
    let start = Instant::now();
    assert_eq!(
        compile(doc, &CompileOptions::default()).strokes.len(),
        INSERTS
    );
    start.elapsed()
}

#[test]
fn unrelated_objects_do_not_slow_down_inserts() {
    let few = time_to_compile(&drawing(0));
    let many = time_to_compile(&drawing(100_000));
    let limit = few * 3 + Duration::from_millis(500);
    assert!(many < limit, "{many:?} against {few:?} without the objects");
}
