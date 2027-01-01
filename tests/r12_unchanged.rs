//! A drawing of R12 (AC1009) with an oblique dimension is read and saved again
//! with nothing changed.

use acadrust::entities::{Dimension, DimensionLinear, EntityType, Line};
use acadrust::io::dwg::crc::crc16;
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    assert_eq!(&bytes[..6], b"AC1009");
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// An empty AC1009 drawing with a block that holds one line.
fn with_block(name: &str) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1009);
    let mut block = BlockRecord::new(name);
    block.handle = doc.allocate_handle();
    block.block_entity_handle = doc.allocate_handle();
    block.block_end_handle = doc.allocate_handle();
    let owner = block.handle;
    doc.block_records.add(block).unwrap();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 8.0, 0.0, 0.0);
    line.common.owner_handle = owner;
    doc.add_entity(EntityType::Line(line)).unwrap();
    doc
}

/// The oblique angle of the only dimension, in degrees.
fn angle(doc: &CadDocument) -> f64 {
    let mut found = doc.entities().filter_map(|entity| match entity {
        EntityType::Dimension(dimension) => match &**dimension {
            Dimension::Linear(linear) => Some(linear.ext_line_rotation.to_degrees()),
            other => panic!("another dimension: {other:?}"),
        },
        _ => None,
    });
    let angle = found.next().expect("the dimension");
    assert!(found.next().is_none());
    angle
}

/// An AC1009 drawing whose dimension has an oblique angle of 20 degrees, as read
/// from a DWG. The writer leaves that angle out, so the file is made in two
/// steps: a dimension that is turned by 20 degrees is saved, and in its record
/// the bit that says "an angle of rotation follows" (256) gives way to the one
/// for the oblique angle (512). Both are stored alike. The checksum is made anew.
fn source() -> CadDocument {
    let mut doc = with_block("PICTURE");
    let mut linear = DimensionLinear::new(Vector3::ZERO, Vector3::new(8.0, 0.0, 0.0));
    linear.definition_point = Vector3::new(8.0, 3.0, 0.0);
    linear.rotation = 20f64.to_radians();
    linear.base.block_name = "PICTURE".to_string();
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Linear(linear)))).unwrap();
    let mut bytes = DwgWriter::write_to_vec(&doc).unwrap();

    // The dimension is the only record between these two addresses.
    let address = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let (start, end) = (address(0x14), address(0x18));
    let record = &mut bytes[start..end];
    assert_eq!(record[0], 23, "a dimension");
    assert_eq!(usize::from(u16::from_le_bytes([record[2], record[3]])), record.len(), "the only record");
    let options = u16::from_le_bytes([record[6], record[7]]);
    assert_eq!(options & (256 | 512), 256, "it has a rotation and no oblique angle");
    record[6..8].copy_from_slice(&(options ^ (256 | 512)).to_le_bytes());
    let checked = record.len() - 2;
    let checksum = crc16(0xC0C1, &record[..checked]);
    record[checked..].copy_from_slice(&checksum.to_le_bytes());

    let source = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert!((angle(&source) - 20.0).abs() < 1e-6, "the source has {}", angle(&source));
    source
}

#[test]
fn an_unchanged_drawing_keeps_the_oblique_angle_of_a_dimension() {
    let again = angle(&through_dwg(&source()));
    println!("\noblique angle in the file: 20; after a save with nothing changed: {again:.1}");
    assert!((again - 20.0).abs() < 1e-6, "{again}");
}

/// Passes: the DXF R12 writer writes the angle.
#[test]
fn a_dxf_r12_keeps_it() {
    let source = source();
    let bytes = DxfWriter::new(&source).with_version(DxfVersion::AC1009).write_to_vec().unwrap();
    let back = DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap();
    assert!((angle(&back) - 20.0).abs() < 1e-6, "{}", angle(&back));
}
