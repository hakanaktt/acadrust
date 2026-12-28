//! Saving a drawing must not turn a qualified APPID into a different local
//! name, or discard the link carried by a genuinely dependent registration.

use acadrust::entities::{EntityType, Line};
use acadrust::io::dwg::dwg_stream_readers::{
    handle_reader::read_handles, object_reader::DwgObjectReader,
};
use acadrust::tables::AppId;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter, Handle};
use std::io::Cursor;

fn add(doc: &mut CadDocument, name: &str) -> Handle {
    let mut entry = AppId::new(name);
    let handle = doc.allocate_handle();
    entry.handle = handle;
    doc.app_ids.add(entry).unwrap();
    handle
}

fn read_dwg(bytes: &[u8]) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn read_dxf(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn check_names(dwg: bool) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1027);
    let marker = "REF|ACDBBLOCKREPETAG";
    let qualified = add(&mut doc, marker);
    let local = add(&mut doc, "REFACDBBLOCKREPETAG");
    let nested = add(&mut doc, "SITE|REF|TAG");
    let malformed = add(&mut doc, "|A||B|");
    let invalid = add(&mut doc, "A?B<C>D/F\\G\"H:K;L*M,N=O");
    let mut line = Line::new();
    let mut data = ExtendedDataRecord::new(marker);
    data.add_value(XDataValue::String("keep".into()));
    line.common.extras_mut().extended_data.upsert_record(data);
    doc.add_entity(EntityType::Line(line)).unwrap();

    for _ in 0..2 {
        doc = if dwg {
            read_dwg(&DwgWriter::write_to_vec(&doc).unwrap())
        } else {
            read_dxf(DxfWriter::new(&doc).write_to_vec().unwrap())
        };
        for (handle, name) in [
            (qualified, marker),
            (local, "REFACDBBLOCKREPETAG"),
            (nested, "SITE|REF|TAG"),
            (malformed, "AB"),
            (invalid, "ABCDFGHKLMNO"),
        ] {
            let found = doc.app_ids.iter().find(|row| row.handle == handle);
            assert_eq!(found.map(|row| row.name.as_str()), Some(name));
        }
        assert!(!doc.unused_app_ids().contains(&qualified));
        assert!(doc.unused_app_ids().contains(&local));
    }
}

#[test]
fn dwg_keeps_distinct_registrations_and_their_xdata() {
    check_names(true);
}

#[test]
fn dxf_keeps_distinct_registrations_and_their_xdata() {
    check_names(false);
}

// Read an independent input. DXF carries the dependency in APPID group 70
// and the attachment on BLOCK. APPID group 330 identifies the table owner.
fn host(version: DxfVersion, name: &str, flags: i16, block_flags: i16) -> CadDocument {
    let version = version.as_str();
    let dxf = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n{version}\n0\nENDSEC\n\
         0\nSECTION\n2\nTABLES\n\
         0\nTABLE\n2\nAPPID\n5\n12\n70\n1\n\
         0\nAPPID\n5\n1002\n330\n12\n100\nAcDbSymbolTableRecord\n\
         100\nAcDbRegAppTableRecord\n2\n{name}\n70\n{flags}\n0\nENDTAB\n\
         0\nTABLE\n2\nBLOCK_RECORD\n5\n1\n70\n1\n\
         0\nBLOCK_RECORD\n5\n2000\n330\n1\n100\nAcDbSymbolTableRecord\n\
         100\nAcDbBlockTableRecord\n2\nRef\n0\nENDTAB\n0\nENDSEC\n\
         0\nSECTION\n2\nBLOCKS\n\
         0\nBLOCK\n5\n2001\n330\n2000\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockBegin\n\
         2\nRef\n70\n{block_flags}\n10\n0\n20\n0\n30\n0\n3\nRef\n1\n./ref.dwg\n\
         0\nENDBLK\n5\n2002\n330\n2000\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockEnd\n\
         0\nENDSEC\n0\nEOF\n"
    );
    read_dxf(dxf.into_bytes())
}

#[test]
fn dxf_keeps_flags_even_when_the_external_file_is_unavailable() {
    for flags in [16, 48, 112, 64, 0] {
        let doc = host(DxfVersion::AC1027, "REF|TAG", flags, 4);
        let binary = DxfWriter::new_binary(&doc).write_to_vec().unwrap();
        let doc = read_dxf(binary);
        let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let lines: Vec<_> = text.lines().map(str::trim).collect();
        let value = flags.to_string();
        assert!(
            lines
                .windows(4)
                .any(|w| w == ["2", "REF|TAG", "70", &value]),
            "APPID group 70 should be {flags}"
        );
    }
}

// Inspect the on-disk fields independently of the document builder. A
// reader reconstructing a pointer from the prefix could mask a writer bug.
fn stored_app(bytes: &[u8], version: DxfVersion) -> (String, i16, u64) {
    let mut input = DwgReader::from_stream(Cursor::new(bytes));
    let info = input.read_file_header().unwrap();
    let handles = read_handles(&input.get_section_buffer("AcDb:Handles", &info).unwrap()).unwrap();
    let offset = handles[&0x1002] - info.objects_base_offset;
    let objects = DwgObjectReader::new(
        input.get_section_buffer("AcDb:AcDbObjects", &info).unwrap(),
        version,
        handles,
    )
    .unwrap();
    let (code, mut record) = objects.read_record_at(offset as usize).unwrap();
    objects.read_common_non_entity_data(&mut record, code);
    let name = record.read_variable_text();
    let flags = if objects.version().r2007_plus() {
        match record.read_bit_short() {
            0 => 0,
            256 => 48,
            value => panic!("unexpected combined flag {value}"),
        }
    } else {
        let referenced = record.read_bit();
        let resolved = record.read_bit_short() == 256;
        let dependent = record.read_bit();
        i16::from(referenced) * 64 + i16::from(resolved) * 32 + i16::from(dependent) * 16
    };
    record.read_byte();
    let pointer = record.read_handle();
    record.check_error().unwrap();
    (name, flags, pointer)
}

#[test]
fn dwg_keeps_the_external_block_pointer_across_two_saves() {
    for (version, flags, block_flags) in [
        (DxfVersion::AC1018, 112, 4),
        (DxfVersion::AC1018, 16, 4),
        (DxfVersion::AC1027, 48, 12),
        (DxfVersion::AC1032, 48, 4),
    ] {
        let mut doc = host(version, "REF|TAG", flags, block_flags);
        for _ in 0..2 {
            let link = doc.block_records.get("Ref").unwrap();
            assert!(link.flags.is_xref);
            assert_eq!(link.handle.value(), 0x2000);
            let bytes = DwgWriter::write_to_vec(&doc).unwrap();
            let (name, stored, pointer) = stored_app(&bytes, version);
            assert_eq!(pointer, 0x2000, "{version:?} {flags}");
            assert_eq!(stored, flags);
            assert_eq!(name, "REF|TAG");
            doc = read_dwg(&bytes);
        }
    }
}

#[test]
fn a_separator_alone_or_an_ordinary_block_does_not_create_a_pointer() {
    let version = DxfVersion::AC1018;
    for (name, flags, block_flags) in [
        ("REF|LOCAL", 0, 4),
        ("REF|NESTED|TAG", 16, 4),
        ("REF|TAG", 16, 0),
        ("MISSING|TAG", 16, 4),
    ] {
        let doc = host(version, name, flags, block_flags);
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        assert_eq!(stored_app(&bytes, version), (name.into(), flags, 0));
    }
}
