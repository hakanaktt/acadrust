//! A block record lists the references to its block (the INSERTs, and a block record when one
//! xref is nested in another). Writing a DWG takes time in proportion to that list: four times
//! the inserts of one block take well under sixteen times as long. Each INSERT found in the
//! drawing was checked against the list built so far with a linear search, so the inserts of
//! one block were quadratic to write. The list itself is written as before.

use std::io::Cursor;
use std::time::{Duration, Instant};

use acadrust::entities::{EntityType, Insert, Line};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};

/// A drawing with block `B` (one line) and `n` inserts of it in model space.
fn drawing(n: usize) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut record = BlockRecord::new("B");
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let owner = record.handle;
    doc.block_records.add(record).unwrap();
    let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
    line.common.owner_handle = owner;
    doc.add_entity(EntityType::Line(line)).unwrap();
    for i in 0..n {
        let insert = Insert::new("B", Vector3::new(i as f64, 0.0, 0.0));
        doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    }
    doc
}

fn fastest_write(doc: &CadDocument) -> (Duration, Vec<u8>) {
    let mut best: Option<(Duration, Vec<u8>)> = None;
    for _ in 0..3 {
        let t = Instant::now();
        let bytes = DwgWriter::write_to_vec(doc).unwrap();
        let e = t.elapsed();
        if best.as_ref().is_none_or(|(b, _)| e < *b) {
            best = Some((e, bytes));
        }
    }
    best.unwrap()
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// The handles of the drawing's inserts, in handle order.
fn inserts(doc: &CadDocument) -> Vec<Handle> {
    let mut handles: Vec<Handle> = doc
        .entities()
        .filter(|e| matches!(e, EntityType::Insert(_)))
        .map(|e| e.common().handle)
        .collect();
    handles.sort();
    handles
}

#[test]
fn writing_many_inserts_of_one_block_scales_linearly() {
    const N: usize = 10_000;
    let (small, large) = (drawing(N), drawing(N * 4));
    let (a, _) = fastest_write(&small);
    let (b, bytes) = fastest_write(&large);
    let back = read(bytes);
    assert_eq!(
        back.block_records.get("B").map(|r| r.insert_handles.len()),
        Some(N * 4)
    );
    // Linear is 4x, quadratic 16x; below a few milliseconds the ratio is noise.
    let ratio = b.as_secs_f64() / a.as_secs_f64().max(0.005);
    eprintln!("{N} inserts {a:?}, {} inserts {b:?}, ratio {ratio:.1}", N * 4);
    assert!(
        ratio < 9.0,
        "4x the inserts took {ratio:.1}x as long to write ({a:?} → {b:?})"
    );
}

#[test]
fn the_insert_list_keeps_its_order_and_adds_each_missing_insert_once() {
    let mut doc = drawing(5);
    let i = inserts(&doc);
    // The list the record was read with: its live entries in their order, a
    // repeated one kept, a stale one dropped; then the drawing's other
    // inserts of the block, in handle order.
    let stale = Handle::new(0xFFFF_0000);
    let record = doc.block_records.get("B").unwrap().name.clone();
    doc.block_records.get_mut(&record).unwrap().insert_handles =
        vec![i[3], stale, i[1], i[3]];
    let expected = vec![i[3], i[1], i[3], i[0], i[2], i[4]];

    let back = read(DwgWriter::write_to_vec(&doc).unwrap());
    assert_eq!(back.block_records.get("B").unwrap().insert_handles, expected);

    // Written again from what was read, the list stays as it is.
    let again = read(DwgWriter::write_to_vec(&back).unwrap());
    assert_eq!(again.block_records.get("B").unwrap().insert_handles, expected);

    // Without a stored list it is the inserts in handle order.
    let fresh = read(DwgWriter::write_to_vec(&drawing(5)).unwrap());
    assert_eq!(
        fresh.block_records.get("B").unwrap().insert_handles,
        inserts(&fresh)
    );
}
