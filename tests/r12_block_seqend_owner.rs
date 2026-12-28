//! AC1009 SEQENDs inside BLOCK definitions that name their owner by its offset
//! in the BLOCKS section, with no `0x4000_0000` section marker.
//!
//! The fixture `tests/fixtures/r12_block_seqend_owner/untagged_block_seqend.dwg`
//! holds two such SEQENDs (one closing a POLYLINE, one closing an attributed
//! INSERT). The ENTITIES section holds the same two sequences with absolute
//! owner addresses. See the README next to the fixture for where it comes from.
//!
//! `write_untagged_block_seqend_fixture` regenerates the fixture. It runs only
//! when `ACADRUST_WRITE_BLOCK_SEQEND_FIXTURE` is set, and passes without doing
//! anything otherwise.

use acadrust::entities::Polyline2D;
use acadrust::io::dwg::crc::crc16;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, EntityType};
use std::io::Cursor;
use std::path::PathBuf;

const POLYLINE: u8 = 19;
const INSERT: u8 = 14;
const SEQEND: u8 = 17;
const BLOCK_SECTION_MARKER: u32 = 0x4000_0000;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/r12_block_seqend_owner")
}

fn fixture_bytes() -> Vec<u8> {
    std::fs::read(fixture_dir().join("untagged_block_seqend.dwg")).expect("read fixture")
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// A SEQEND in the BLOCKS section, with the record that opened its sequence.
struct BlockSeqend {
    /// File offset of the SEQEND record.
    record: usize,
    /// File offset of the POLYLINE or INSERT that opened the sequence.
    owner: usize,
    /// File offset of the 4-byte owner field.
    field: usize,
    /// Start of the BLOCKS section.
    section_start: usize,
}

impl BlockSeqend {
    fn stored(&self, bytes: &[u8]) -> u32 {
        u32_at(bytes, self.field)
    }

    fn untagged_offset(&self) -> u32 {
        (self.owner - self.section_start) as u32
    }
}

/// Walks the BLOCKS section record by record (type, flag, u16 size, ..., CRC)
/// and pairs each SEQEND with the POLYLINE or INSERT before it.
fn block_seqends(bytes: &[u8]) -> Vec<BlockSeqend> {
    let start = u32_at(bytes, 0x1c) as usize;
    let size = (u32_at(bytes, 0x20) & !BLOCK_SECTION_MARKER) as usize;
    let mut offset = start;
    let mut owner = None;
    let mut found = Vec::new();
    while offset < start + size {
        let kind = bytes[offset] & 0x7f;
        let length = u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]) as usize;
        assert!(length > 0, "zero-length record at {offset:#x}");
        match kind {
            POLYLINE | INSERT => owner = Some(offset),
            SEQEND => found.push(BlockSeqend {
                record: offset,
                owner: owner.take().expect("SEQEND without an open sequence"),
                // The owner is the last field before the 2-byte CRC.
                field: offset + length - 6,
                section_start: start,
            }),
            _ => {}
        }
        offset += length;
    }
    assert_eq!(offset, start + size, "BLOCKS walk overran the section");
    found
}

fn assert_holds_untagged_block_owners(bytes: &[u8]) {
    let seqends = block_seqends(bytes);
    assert_eq!(
        seqends.len(),
        2,
        "fixture should hold two BLOCKS-section SEQENDs"
    );
    for seqend in &seqends {
        assert_eq!(
            seqend.stored(bytes),
            seqend.untagged_offset(),
            "SEQEND at {:#x} should name its owner at {:#x} by the untagged BLOCKS offset",
            seqend.record,
            seqend.owner
        );
    }
}

fn block_entities<'a>(document: &'a CadDocument, name: &str) -> Vec<&'a EntityType> {
    let block = document
        .block_records
        .get(name)
        .unwrap_or_else(|| panic!("block {name} missing"));
    block
        .entity_handles
        .iter()
        .map(|handle| document.get_entity(*handle).expect("block entity"))
        .collect()
}

fn closed_square(entities: &[&EntityType]) -> Polyline2D {
    let polylines: Vec<&Polyline2D> = entities
        .iter()
        .filter_map(|entity| match entity {
            EntityType::Polyline2D(polyline) => Some(polyline.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(polylines.len(), 1, "expected one 2D polyline");
    let polyline = polylines[0].clone();
    assert!(polyline.is_closed());
    assert_eq!(polyline.vertices.len(), 4);
    polyline
}

fn attribute_values(entities: &[&EntityType], block_name: &str) -> Vec<(String, String)> {
    let inserts: Vec<_> = entities
        .iter()
        .filter_map(|entity| match entity {
            EntityType::Insert(insert) if insert.block_name == block_name => Some(insert),
            _ => None,
        })
        .collect();
    assert_eq!(inserts.len(), 1, "expected one INSERT of {block_name}");
    inserts[0]
        .attributes
        .iter()
        .map(|attribute| (attribute.tag.clone(), attribute.value.clone()))
        .collect()
}

#[test]
fn reads_block_seqends_named_by_untagged_blocks_offset() {
    let bytes = fixture_bytes();
    assert_holds_untagged_block_owners(&bytes);

    let document = DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read AC1009 drawing with untagged BLOCKS SEQEND owners");

    let frame = block_entities(&document, "FRAME");
    let square = closed_square(&frame);
    assert_eq!(square.vertices[2].location.x, 10.0);
    assert_eq!(square.vertices[2].location.y, 10.0);
    assert_eq!(
        attribute_values(&frame, "TAG"),
        [("ID".to_string(), "B1".to_string())]
    );
}

#[test]
fn model_space_sequences_still_read_beside_untagged_block_owners() {
    let document = DwgReader::from_stream(Cursor::new(fixture_bytes()))
        .read()
        .expect("read AC1009 drawing with untagged BLOCKS SEQEND owners");

    let model: Vec<&EntityType> = document
        .entities()
        .filter(|entity| {
            !document
                .block_records
                .get("FRAME")
                .unwrap()
                .entity_handles
                .contains(&entity.common().handle)
        })
        .collect();
    let square = closed_square(&model);
    assert_eq!(square.vertices[0].location.x, 20.0);
    assert_eq!(
        attribute_values(&model, "TAG"),
        [("ID".to_string(), "M1".to_string())]
    );
    assert!(model.iter().any(
        |entity| matches!(entity, EntityType::Insert(insert) if insert.block_name == "FRAME")
    ));
}

/// Writes `untagged_block_seqend.dwg` from `source.dxf`: this crate's
/// `DwgWriter` stores absolute owner addresses, so each BLOCKS-section SEQEND
/// is rewritten to its owner's untagged BLOCKS offset and its CRC recomputed.
#[test]
fn write_untagged_block_seqend_fixture() {
    if std::env::var_os("ACADRUST_WRITE_BLOCK_SEQEND_FIXTURE").is_none() {
        return;
    }
    let dxf = std::fs::read(fixture_dir().join("source.dxf")).expect("read source.dxf");
    let document = DxfReader::from_reader(Cursor::new(dxf))
        .expect("open source.dxf")
        .read()
        .expect("read source.dxf");
    let mut bytes = DwgWriter::write_to_vec(&document).expect("write AC1009 DWG");
    assert_eq!(&bytes[..6], b"AC1009");

    let seqends = block_seqends(&bytes);
    assert_eq!(seqends.len(), 2);
    for seqend in &seqends {
        assert_eq!(
            seqend.stored(&bytes),
            seqend.owner as u32,
            "the writer is expected to store the absolute owner address"
        );
        bytes[seqend.field..seqend.field + 4]
            .copy_from_slice(&seqend.untagged_offset().to_le_bytes());
        let crc_at = seqend.field + 4;
        let crc = crc16(0xC0C1, &bytes[seqend.record..crc_at]);
        bytes[crc_at..crc_at + 2].copy_from_slice(&crc.to_le_bytes());
    }
    assert_holds_untagged_block_owners(&bytes);
    std::fs::write(fixture_dir().join("untagged_block_seqend.dwg"), bytes).expect("write fixture");
}
