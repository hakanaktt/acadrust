//! Before R2004 the entities of a block are a chain. An entity kept as its
//! stored bytes gets the links of the drawing it is written into.

use std::io::Cursor;

use acadrust::entities::{Line, UnknownEntity};
use acadrust::io::dwg::dwg_stream_readers::{
    handle_reader::read_handles, object_reader::DwgObjectReader,
};
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType, Vector3};

struct Stored {
    raw: Vec<u8>,
    prev: Option<u64>,
    next: Option<u64>,
}

/// The records of `lines` in a written file: their bytes and links.
fn stored(bytes: &[u8], version: DxfVersion, lines: &[Handle]) -> Vec<Stored> {
    let mut reader = DwgReader::from_stream(Cursor::new(bytes));
    let info = reader.read_file_header().unwrap();
    let mut handles =
        read_handles(&reader.get_section_buffer("AcDb:Handles", &info).unwrap()).unwrap();
    #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
    for offset in handles.values_mut() {
        *offset -= info.objects_base_offset;
    }
    let section = reader.get_section_buffer("AcDb:AcDbObjects", &info).unwrap();
    let objects = DwgObjectReader::new(section, version, handles).unwrap();
    lines
        .iter()
        .map(|line| {
            let offset = objects.offset_for(line.value()).unwrap();
            let (code, mut record) = objects.read_record_at(offset as usize).unwrap();
            let raw = record.raw_merged_data();
            let common = objects.read_common_entity_data(&mut record, code);
            // Past the header, so the whole record still reads after its
            // links changed width.
            assert_ne!(common.layer_handle, 0);
            record.check_error().unwrap();
            // Without links, the neighbours are the handles either side.
            let beside = |at: Option<u64>, implied: u64| Some(at.unwrap_or(implied)).filter(|h| *h != 0);
            Stored {
                raw,
                prev: beside(common.prev_entity_handle, line.value() - 1),
                next: beside(common.next_entity_handle, line.value() + 1),
            }
        })
        .collect()
}

fn line(x: f64) -> EntityType {
    EntityType::Line(Line::from_points(Vector3::new(x, 0.0, 0.0), Vector3::new(x, 1.0, 0.0)))
}

#[test]
fn entities_kept_as_bytes_join_the_chain_they_are_written_into() {
    for version in [DxfVersion::AC1012, DxfVersion::AC1014, DxfVersion::AC1015] {
        let mut doc = CadDocument::with_version(version);
        let lines: Vec<Handle> = (0..4).map(|x| doc.add_entity(line(f64::from(x))).unwrap()).collect();
        let source = stored(&DwgWriter::write_to_vec(&doc).unwrap(), version, &lines);

        // The lines as an unknown class's records, the second one gone and
        // a new one at the end.
        for (handle, record) in lines.iter().zip(source) {
            let mut entity = UnknownEntity::new("ACME_LINE");
            entity.common = doc.get_entity(*handle).unwrap().common().clone();
            entity.common.raw_record = None;
            entity.raw_dwg_data = Some(record.raw);
            entity.dwg_source_version = Some(version);
            doc.replace_entity_arc(*handle, std::sync::Arc::new(EntityType::Unknown(Box::new(entity))));
        }
        doc.remove_entity(lines[1]);
        let added = doc.add_entity(line(9.0)).unwrap();

        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let chain = [lines[0], lines[2], lines[3], added];
        let links = stored(&bytes, version, &chain);
        for (at, link) in links.iter().enumerate() {
            let value = |at: Option<usize>| at.and_then(|at| chain.get(at)).map(|h| h.value());
            assert_eq!(link.prev, value(at.checked_sub(1)), "{version:?}: before {at}");
            assert_eq!(link.next, value(Some(at + 1)), "{version:?}: after {at}");
        }
        // The lines read back where they were.
        let back = DwgReader::from_stream(Cursor::new(&bytes)).read().unwrap();
        for (handle, x) in [(lines[0], 0.0), (lines[2], 2.0), (lines[3], 3.0)] {
            assert!(
                matches!(back.get_entity(handle), Some(EntityType::Line(l)) if l.start.x == x && l.end.y == 1.0),
                "{version:?}: {handle:?}"
            );
        }
    }
}
