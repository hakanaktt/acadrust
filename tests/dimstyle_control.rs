// In three of the library's test drawings, the dimension style control record
// holds two more handles after its ordinary entries, counted by one byte.
// A read and a write must keep those handles.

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

use acadrust::io::dwg::{
    dwg_document_builder::DwgDocumentBuilder,
    dwg_stream_readers::merged_reader::DwgMergedReader,
    dwg_stream_writers::object_writer::DwgObjectWriter,
};
use acadrust::tables::{BlockRecord, DimStyle};
use acadrust::{CadDocument, Handle};

fn control_body(bytes: &[u8]) -> (DxfVersion, u64, DwgMergedReader) {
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
        if kind == OBJ_DIMSTYLE_CONTROL {
            objects.read_common_non_entity_data(&mut bits, kind);
            return (version, handle, bits);
        }
    }
    panic!("missing DIMSTYLE_CONTROL record");
}

struct DimStyleControlWire {
    version: DxfVersion,
    extra_count: u8,
    extras: Vec<(u64, DwgReferenceType)>,
    handle_bits_left: i64,
}

impl DimStyleControlWire {
    fn read(bytes: &[u8]) -> Self {
        let (version, handle, mut bits) = control_body(bytes);
        let count = bits.read_bit_long();
        assert!(
            bits.main_remaining_bits() >= 8,
            "{version:?}: missing DIMSTYLE_CONTROL pointer count byte"
        );
        let extra_count = bits.read_byte();
        for _ in 0..count {
            bits.read_handle_reference(handle);
        }
        let extras = (0..extra_count)
            .map(|_| bits.read_handle_reference(handle))
            .collect();
        bits.check_error().unwrap();
        Self {
            version,
            extra_count,
            extras,
            handle_bits_left: bits.handle_remaining_bits(),
        }
    }
}

#[test]
fn rewrite_keeps_zero_dimstyle_extra_count() {
    let bytes = include_bytes!("anonymous-names.dwg");
    assert_eq!(DimStyleControlWire::read(bytes).extra_count, 0);
    assert_eq!(DimStyleControlWire::read(&rewrite(bytes)).extra_count, 0);
}

#[test]
fn rewrite_keeps_reversed_dimstyle_extra_pointers() {
    let bytes = include_bytes!("fixtures/issue1583/annotative-mixed-2007.dwg");
    let original = DimStyleControlWire::read(bytes);
    assert_eq!(
        original.extras,
        [
            (0x137, DwgReferenceType::HardPointer),
            (0x27, DwgReferenceType::HardPointer),
        ]
    );
    let rewritten = DimStyleControlWire::read(&rewrite(bytes));
    assert_eq!(
        (rewritten.extra_count, rewritten.extras),
        (original.extra_count, original.extras),
        "DIMSTYLE_CONTROL extra pointers must keep the stored order"
    );
}

#[test]
fn write_keeps_only_dimstyle_entry_pointers_from_header() {
    let original = DimStyleControlWire::read(ANNOTATIVE_2018);
    let first = original.extras[1].0;
    let last = original.extras[0].0;
    let mut doc = DwgReader::from_stream(Cursor::new(ANNOTATIVE_2018))
        .read()
        .unwrap();
    doc.header.dimstyle_control_pointers = vec![
        Handle::new(first),
        doc.header.dimstyle_control_handle,
        Handle::new(last),
    ];

    let written = DimStyleControlWire::read(&DwgWriter::write_to_vec(&doc).unwrap());
    assert_eq!(
        (written.extra_count, written.extras),
        (
            2,
            vec![
                (first, DwgReferenceType::HardPointer),
                (last, DwgReferenceType::HardPointer),
            ],
        ),
        "DIMSTYLE_CONTROL must write only pointers to dimension style entries, in header order"
    );
}

#[test]
fn write_limits_dimstyle_pointers_after_filtering() {
    let mut doc = DwgReader::from_stream(Cursor::new(ANNOTATIVE_2018))
        .read()
        .unwrap();
    let [first, second] = doc.header.dimstyle_control_pointers[..] else {
        panic!("expected two dimension style pointers in the source drawing");
    };
    doc.header.dimstyle_control_pointers = std::iter::once(doc.header.dimstyle_control_handle)
        .chain([second, first].into_iter().cycle().take(256))
        .collect();

    let written = DimStyleControlWire::read(&DwgWriter::write_to_vec(&doc).unwrap());
    assert_eq!(written.extra_count, 255, "count of valid pointers written");
    let expected: Vec<_> = [second, first]
        .into_iter()
        .cycle()
        .take(255)
        .map(|handle| (handle.value(), DwgReferenceType::HardPointer))
        .collect();
    assert_eq!(written.extras, expected, "first 255 valid hard pointers");
    assert!(
        written.handle_bits_left < 8,
        "unexpected handle after the 255 pointers"
    );
}

#[test]
fn rewrite_preserves_repeated_dimstyle_pointers() {
    let mut doc = DwgReader::from_stream(Cursor::new(ANNOTATIVE_2018))
        .read()
        .unwrap();
    let [first, second] = doc.header.dimstyle_control_pointers[..] else {
        panic!("expected two dimension style pointers in the source drawing");
    };
    doc.header.dimstyle_control_pointers = vec![first, second, first];

    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let rewritten = DimStyleControlWire::read(&rewrite(&bytes));
    let expected = [first, second, first]
        .map(|handle| (handle.value(), DwgReferenceType::HardPointer));
    assert_eq!(rewritten.extra_count, 3, "count including repeated pointers");
    assert_eq!(rewritten.extras, expected, "repeated pointers in stored order");
}

#[test]
fn r14_dimstyle_control_has_no_pointer_count_or_second_list() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1014);
    let style = doc.dim_styles.iter().next().unwrap().handle;
    doc.header.dimstyle_control_pointers = vec![style];

    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let (version, handle, mut bits) = control_body(&bytes);
    assert_eq!(version, DxfVersion::AC1014);
    let count = bits.read_bit_long();
    assert!(
        bits.main_remaining_bits() < 8,
        "unexpected pointer count byte in an R14 DIMSTYLE_CONTROL"
    );
    let entries: Vec<_> = (0..count)
        .map(|_| bits.read_handle_reference(handle).0)
        .collect();
    assert!(entries.contains(&style.value()));
    bits.check_error().unwrap();
    assert!(
        bits.handle_remaining_bits() < 8,
        "unexpected second handle list in an R14 DIMSTYLE_CONTROL"
    );
}

fn check_early_dimstyle_pointers(version: DxfVersion) {
    let mut doc = CadDocument::with_version(version);
    let first = doc.dim_styles.iter().next().unwrap().handle;
    let mut style = DimStyle::new("AnotherDimensionStyle");
    style.handle = doc.allocate_handle();
    let second = style.handle;
    doc.dim_styles.add(style).unwrap();
    let pointers = [second, first];
    doc.header.dimstyle_control_pointers = pointers.to_vec();

    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let written = DimStyleControlWire::read(&bytes);
    assert_eq!(written.version, version);
    assert_eq!(written.extra_count, 2, "{version:?}: pointer count");
    assert_eq!(
        written.extras,
        pointers.map(|handle| (handle.value(), DwgReferenceType::HardPointer)),
        "{version:?}: stored hard pointers in order"
    );

    let reread = DwgReader::from_stream(Cursor::new(&bytes)).read().unwrap();
    assert_eq!(
        reread.header.dimstyle_control_pointers, pointers,
        "{version:?}: reread pointer list"
    );
}

#[test]
fn r2000_keeps_nonempty_dimstyle_pointers() {
    check_early_dimstyle_pointers(DxfVersion::AC1015);
}

#[test]
fn r2004_keeps_nonempty_dimstyle_pointers() {
    check_early_dimstyle_pointers(DxfVersion::AC1018);
}

#[test]
fn dimstyle_pointers_follow_style_relocated_by_reader() {
    let version = DxfVersion::AC1032;
    let old = Handle::new(0x1234);
    let mut source = CadDocument::with_version(version);
    let sibling = source.dim_styles.iter().next().unwrap().handle;
    let mut style = DimStyle::new("SharedHandle");
    style.handle = old;
    source.dim_styles.add(style).unwrap();
    source.header.dimstyle_control_pointers = vec![old, sibling, old];
    let (bytes, records, _, _) = DwgObjectWriter::new(&source).unwrap().write();
    let offsets = records
        .into_iter()
        .map(|(handle, offset)| (handle, i64::from(offset)))
        .collect();
    let objects = DwgObjectReader::new(bytes, version, offsets).unwrap();

    let mut read = CadDocument::with_version(version);
    let mut block = BlockRecord::new("SharedHandle");
    block.handle = old;
    read.block_records.add(block).unwrap();
    read.header.current_dimstyle_handle = old;
    DwgDocumentBuilder::new(objects).build(&mut read);

    let moved = read.dim_styles.get("SharedHandle").unwrap().handle;
    assert_ne!(moved, old, "reader must relocate the colliding style");
    assert_eq!(read.header.current_dimstyle_handle, moved);
    assert_eq!(
        read.header.dimstyle_control_pointers,
        [moved, sibling, moved],
        "both pointers must follow the relocated style"
    );
}
