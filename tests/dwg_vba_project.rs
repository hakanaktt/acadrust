//! The VBA project of a drawing survives reading and writing. From R2004 on a
//! DWG holds it in the `AcDb:VBAProject` section and the `VBA_PROJECT` object
//! holds only its size; R2000 holds the bytes in the object.

use std::io::Cursor;

use acadrust::compound_file::{
    CompoundEntry, CompoundFile, CompoundStorage, CompoundStream, CompoundStreamContent,
    StructuredStoragePayload,
};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::{ClassObject, ClassObjectData, ObjectType, VbaProject};
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DxfReader, DxfWriter};

const SECTION: &str = "AcDb:VBAProject";

fn stream(name: &str, data: Vec<u8>) -> CompoundEntry {
    CompoundEntry::Stream(CompoundStream {
        name: name.to_string(),
        class_id: [0; 16],
        state_bits: 0,
        creation_time: 0,
        modified_time: 0,
        content: CompoundStreamContent::decode(name, &data),
    })
}

/// The bytes of a small compound file, `size` setting how large its one
/// module stream is.
fn project(size: usize) -> Vec<u8> {
    let mut compound = CompoundFile::default();
    let mut vba = CompoundStorage::root();
    vba.name = "VBA".to_string();
    vba.entries.push(stream(
        "Module1",
        (0..size).map(|i| (i % 251) as u8).collect(),
    ));
    compound.root.entries.push(CompoundEntry::Storage(vba));
    compound
        .root
        .entries
        .push(stream("PROJECT", b"Name=\"Synthetic\"\r\n".to_vec()));
    StructuredStoragePayload::decode(&compound.encode()).encode()
}

fn document(version: DxfVersion, bytes: &[u8]) -> CadDocument {
    let mut document = CadDocument::new();
    document.version = version;
    let root = document.ensure_named_objects_dictionary();
    let handle = document.allocate_handle();
    let mut object = ClassObject::new(ClassObjectData::VbaProject(Box::new(VbaProject {
        storage: StructuredStoragePayload::decode(bytes),
    })));
    object.handle = handle;
    object.owner = root;
    document
        .objects
        .insert(handle, ObjectType::ClassObject(object));
    match document.objects.get_mut(&root) {
        Some(ObjectType::Dictionary(dictionary)) => {
            dictionary.insert("VBAProject", handle);
        }
        other => panic!("no root dictionary: {other:?}"),
    }
    document
}

fn stored(document: &CadDocument) -> Vec<u8> {
    document
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::ClassObject(object) => match &object.data {
                ClassObjectData::VbaProject(project) => Some(project.storage.encode()),
                _ => None,
            },
            _ => None,
        })
        .expect("the VBA_PROJECT object")
}

fn write(document: &CadDocument) -> Vec<u8> {
    DwgWriter::write_to_vec(document).expect("write DWG")
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

#[track_caller]
fn assert_same(actual: &[u8], expected: &[u8]) {
    assert!(
        actual == expected,
        "VBA project differs: {} bytes, expected {}",
        actual.len(),
        expected.len()
    );
}

/// Write, check the file's layout, read, and write and read once more.
fn round_trip(version: DxfVersion, size: usize) {
    let bytes = project(size);
    let dwg = write(&document(version, &bytes));

    let mut reader = DwgReader::from_stream(Cursor::new(dwg.clone()));
    let info = reader.read_file_header().expect("file header");
    let section = reader
        .get_section_buffer(SECTION, &info)
        .expect("the AcDb:VBAProject section");
    assert_eq!(section.len(), bytes.len() + 20);
    assert_eq!(section[..8], [0; 8]);
    assert_eq!(section[8..12], (bytes.len() as u32).to_le_bytes());
    assert_same(&section[16..16 + bytes.len()], &bytes);
    assert_eq!(section[16 + bytes.len()..], [0; 4]);

    let first = read(dwg);
    assert_same(&stored(&first), &bytes);
    assert_same(&stored(&read(write(&first))), &bytes);
}

#[test]
fn r2000_keeps_the_project_in_the_object() {
    let bytes = project(3000);
    let first = read(write(&document(DxfVersion::AC1015, &bytes)));
    assert_same(&stored(&first), &bytes);
}

#[test]
fn r2004_writes_and_reads_the_section() {
    round_trip(DxfVersion::AC1018, 3000);
}

#[test]
fn r2007_writes_and_reads_the_section() {
    round_trip(DxfVersion::AC1021, 3000);
}

#[test]
fn r2010_writes_and_reads_the_section() {
    round_trip(DxfVersion::AC1024, 3000);
}

#[test]
fn r2013_writes_and_reads_the_section() {
    round_trip(DxfVersion::AC1027, 3000);
}

#[test]
fn r2018_writes_and_reads_the_section() {
    round_trip(DxfVersion::AC1032, 3000);
}

/// Larger than one default page of either container.
#[test]
fn a_large_project_round_trips() {
    round_trip(DxfVersion::AC1032, 200_000);
    round_trip(DxfVersion::AC1021, 200_000);
}

/// Larger than the largest page the reader accepts.
#[test]
fn a_project_of_several_pages_round_trips() {
    round_trip(DxfVersion::AC1032, 5 * 1024 * 1024);
}

#[test]
fn saving_to_another_version_keeps_the_project() {
    let bytes = project(3000);
    let mut current = read(write(&document(DxfVersion::AC1032, &bytes)));
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1021,
        DxfVersion::AC1018,
        DxfVersion::AC1032,
    ] {
        current.version = version;
        current = read(write(&current));
        assert_same(&stored(&current), &bytes);
    }
}

#[test]
fn dxf_and_dwg_hand_the_project_to_each_other() {
    let bytes = project(3000);
    let dxf = DxfWriter::new(&document(DxfVersion::AC1032, &bytes))
        .write_to_vec()
        .expect("write DXF");
    let from_dxf = DxfReader::from_reader(Cursor::new(dxf))
        .expect("open DXF")
        .read()
        .expect("read DXF");
    let from_dwg = read(write(&from_dxf));
    assert_same(&stored(&from_dwg), &bytes);

    let dxf = DxfWriter::new(&from_dwg).write_to_vec().expect("write DXF");
    let again = DxfReader::from_reader(Cursor::new(dxf))
        .expect("open DXF")
        .read()
        .expect("read DXF");
    assert_same(&stored(&again), &bytes);
}

#[test]
fn a_damaged_section_does_not_fail_the_drawing() {
    let bytes = project(3000);
    let mut dwg = write(&document(DxfVersion::AC1032, &bytes));
    let mut header = [0u8; 16];
    header[8..12].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    header[12] = 0x19;
    let at = dwg
        .windows(header.len())
        .position(|window| window == header)
        .expect("the section header, stored uncompressed");
    dwg[at + 8..at + 12].copy_from_slice(&u32::MAX.to_le_bytes());

    let strict = read(dwg.clone());
    assert!(stored(&strict).is_empty());
    DwgReader::from_stream(Cursor::new(dwg))
        .recover()
        .expect("recover");
}

#[test]
fn recovery_reads_the_section() {
    let bytes = project(3000);
    let dwg = write(&document(DxfVersion::AC1032, &bytes));
    let outcome = DwgReader::from_stream(Cursor::new(dwg))
        .recover()
        .expect("recover");
    assert_same(&stored(&outcome.document), &bytes);
}
