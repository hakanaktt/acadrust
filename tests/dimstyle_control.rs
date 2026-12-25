// In three of the library's test drawings, the dimension style control record
// holds two more handles after its ordinary entries, counted by one byte.
// Reading and writing the drawings loses those handles.

use acadrust::io::dwg::{
    dwg_reference_type::DwgReferenceType,
    dwg_stream_readers::{
        handle_reader::read_handles,
        object_reader::{
            common::{OBJ_DIMSTYLE, OBJ_DIMSTYLE_CONTROL},
            DwgObjectReader,
        },
    },
};
use acadrust::{DwgReader, DwgWriter, DxfVersion};
use std::io::Cursor;

const ANNOTATIVE_2018: &[u8] = include_bytes!("fixtures/issue177/annotative_2018.dwg");
const ANNOTATIVE_BLOCK_2013: &[u8] = include_bytes!("fixtures/issue1583/annotative-block-2013.dwg");
const ANNOTATIVE_BLOCK_2007: &[u8] = include_bytes!("fixtures/issue1583/annotative-block-2007.dwg");

struct DimStyleControl {
    objects: DwgObjectReader,
    entries: Vec<u64>,
    extra_count: u8,
    extras: Vec<(u64, DwgReferenceType)>,
}

impl DimStyleControl {
    fn read(bytes: &[u8]) -> Self {
        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let header = reader.read_file_header().unwrap();
        let version = DxfVersion::from_version_string(&header.version_string);
        let mut handles =
            read_handles(&reader.get_section_buffer("AcDb:Handles", &header).unwrap()).unwrap();
        handles
            .values_mut()
            .for_each(|offset| *offset -= header.objects_base_offset);
        let objects = DwgObjectReader::new(
            reader.get_section_buffer("AcDb:AcDbObjects", &header).unwrap(),
            version,
            handles,
        )
        .unwrap();

        for handle in objects.handles() {
            let Some(offset) = objects.offset_for(handle) else {
                continue;
            };
            let Ok((kind, mut bits)) = objects.read_record_at(offset as usize) else {
                continue;
            };
            if kind != OBJ_DIMSTYLE_CONTROL {
                continue;
            }

            objects.read_common_non_entity_data(&mut bits, kind);
            let count = bits.read_bit_long();
            let extra_count = bits.read_byte();
            let entries = (0..count)
                .map(|_| bits.read_handle_reference(handle).0)
                .collect();
            let extras = (0..extra_count)
                .map(|_| bits.read_handle_reference(handle))
                .collect();
            return Self {
                objects,
                entries,
                extra_count,
                extras,
            };
        }
        panic!("missing DIMSTYLE_CONTROL record");
    }

    fn kind_of(&self, handle: u64) -> Option<i16> {
        let offset = self.objects.offset_for(handle)?;
        self.objects
            .read_record_at(offset as usize)
            .ok()
            .map(|(kind, _)| kind)
    }
}

fn rewrite(bytes: &[u8]) -> Vec<u8> {
    let doc = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    DwgWriter::write_to_vec(&doc).unwrap()
}

fn check_original_pointers(bytes: &[u8]) {
    let original = DimStyleControl::read(bytes);
    assert_eq!(original.extra_count, 2);
    for &(handle, reference_type) in &original.extras {
        assert_eq!(reference_type, DwgReferenceType::HardPointer);
        assert_eq!(original.kind_of(handle), Some(OBJ_DIMSTYLE));
        assert!(original.entries.contains(&handle));
    }
    rewrite(bytes);
}

fn check_entry_handles_survive(bytes: &[u8]) {
    let mut original = DimStyleControl::read(bytes).entries;
    let mut rewritten = DimStyleControl::read(&rewrite(bytes)).entries;
    for handles in [&mut original, &mut rewritten] {
        handles.retain(|&handle| handle != 0);
        handles.sort_unstable();
    }
    assert_eq!(rewritten, original);
}

fn check_extra_pointers_survive(bytes: &[u8]) {
    let original = DimStyleControl::read(bytes);
    let rewritten = DimStyleControl::read(&rewrite(bytes));
    assert_eq!(
        (rewritten.extra_count, rewritten.extras),
        (original.extra_count, original.extras),
        "DIMSTYLE_CONTROL extra pointers after rewriting versus the original"
    );
}

#[test]
fn r2018_original_extra_pointers_target_dimstyle_entries() {
    check_original_pointers(ANNOTATIVE_2018);
}

#[test]
fn r2018_keeps_dimstyle_entry_handles() {
    check_entry_handles_survive(ANNOTATIVE_2018);
}

#[test]
fn r2018_keeps_dimstyle_extra_pointers() {
    check_extra_pointers_survive(ANNOTATIVE_2018);
}

#[test]
fn r2013_original_extra_pointers_target_dimstyle_entries() {
    check_original_pointers(ANNOTATIVE_BLOCK_2013);
}

#[test]
fn r2013_keeps_dimstyle_entry_handles() {
    check_entry_handles_survive(ANNOTATIVE_BLOCK_2013);
}

#[test]
fn r2013_keeps_dimstyle_extra_pointers() {
    check_extra_pointers_survive(ANNOTATIVE_BLOCK_2013);
}

#[test]
fn r2007_original_extra_pointers_target_dimstyle_entries() {
    check_original_pointers(ANNOTATIVE_BLOCK_2007);
}

#[test]
fn r2007_keeps_dimstyle_entry_handles() {
    check_entry_handles_survive(ANNOTATIVE_BLOCK_2007);
}

#[test]
fn r2007_keeps_dimstyle_extra_pointers() {
    check_extra_pointers_survive(ANNOTATIVE_BLOCK_2007);
}
