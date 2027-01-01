#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::add_alignment;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::types::{DxfVersion, Vector2};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

#[test]
fn r2007_writes_the_proxy_string_stream_in_311_before_the_data() {
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1032;
    let points = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)];
    let handle = add_alignment(&mut doc, "Alignment 1", &points, None).unwrap();
    let bytes = DxfWriter::new(&doc)
        .with_version(DxfVersion::AC1021)
        .write_to_vec()
        .unwrap();

    // R2007 uses 96 and 93 for the bit counts. A reader that trusts 93
    // will discard any string bytes appended to the main 310 stream.
    let text = std::str::from_utf8(&bytes).unwrap();
    let mut lines = text.lines();
    let mut groups = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        groups.push((code.trim(), value.trim()));
    }
    let mut seen = (false, false);
    for record in groups.split(|(code, _)| *code == "0") {
        let Some(index) = record.iter().position(|(code, _)| *code == "96") else {
            continue;
        };
        let entity = record.contains(&("100", "AcDbProxyEntity"));
        let object = record.contains(&("100", "AcDbProxyObject"));
        if !entity && !object {
            continue;
        }
        let bits = record[index].1.parse::<usize>().unwrap();
        if bits == 0 {
            continue;
        }
        let chunks = &record[index + 1..];
        let count = chunks.iter().take_while(|(code, _)| *code == "311").count();
        let size: usize = chunks[..count].iter().map(|(_, hex)| hex.len() / 2).sum();
        assert_eq!(size, bits.div_ceil(8), "missing proxy string bytes in 311");
        assert_eq!(chunks[count].0, "93");
        seen.0 |= entity;
        seen.1 |= object;
    }
    assert_eq!(seen, (true, true));
    let mut dxf = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    dxf.version = DxfVersion::AC1032;
    let dwg = DwgWriter::write_to_vec(&dxf).unwrap();
    let back = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    let Some(EntityType::Extended(entity)) = back.get_entity(handle) else {
        panic!("missing alignment")
    };
    let ExtendedEntityData::Civil(data) = &entity.data else {
        panic!("missing civil class")
    };
    assert_eq!(data.dxf_name, "AECC_ALIGNMENT");
    assert!(data
        .decode()
        .strings
        .iter()
        .any(|name| name == "Alignment 1"));
}
