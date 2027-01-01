//! The R2010+ string stream of a binary proxy (`162` + `311` chunks).
//!
//! From R2010 AutoCAD writes a proxy whose data carries strings as
//!
//! ```text
//! 70 0  [160 n  310 ...]  162 <string bits>  311 ...  161 <data bits>  310 ...  refs  94 0
//! ```
//!
//! The string stream has its own `311` chunks, ahead of the data. The reader
//! dropped them for ACAD_PROXY_OBJECT (and then took the tail of the data as
//! the string stream) and appended them to the data for ACAD_PROXY_ENTITY
//! (the two streams came back swapped). The writer wrote the string stream
//! after the data in the `310` chunks, which AutoCAD reads as data.

use acadrust::{
    entities::{EntityType, ExtendedEntityData},
    objects::{ObjectType, ProxyObject, ProxyPayload},
    types::DxfVersion,
    CadDocument, DxfReader, DxfWriter,
};
use std::io::Cursor;

/// String stream of the records below: 24 bits.
const TEXT: &str = "C0A1B2";
const TEXT_BITS: u32 = 24;
/// Main data of the records below: 40 bits.
const DATA: &str = "123456789A";
const DATA_BITS: u32 = 40;

fn hex(value: &str) -> Vec<u8> {
    value
        .as_bytes()
        .as_chunks::<2>().0.iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// The proxy body as AutoCAD 2018+ writes it, after the subclass marker.
fn body(proxy_id: &str, graphics: bool) -> Vec<(i32, String)> {
    let mut pairs: Vec<(i32, String)> = vec![
        (90, proxy_id.into()),
        (91, "500".into()),
        (71, "33".into()),
        (97, "378".into()),
        (70, "0".into()),
    ];
    if graphics {
        // An empty graphics metafile: size 8, no records.
        pairs.extend([(160, "8".into()), (310, "0800000000000000".into())]);
    }
    pairs.extend([
        (162, TEXT_BITS.to_string()),
        (311, TEXT.into()),
        (161, DATA_BITS.to_string()),
        (310, DATA.into()),
        (94, "0".into()),
    ]);
    pairs
}

/// An AC1032 DXF with one class of each kind, a proxy entity of the first
/// and a proxy object of the second, both with a string stream.
fn dxf() -> Vec<u8> {
    let mut pairs: Vec<(i32, String)> = vec![
        (0, "SECTION".into()),
        (2, "HEADER".into()),
        (9, "$ACADVER".into()),
        (1, "AC1032".into()),
        (9, "$HANDSEED".into()),
        (5, "400".into()),
        (0, "ENDSEC".into()),
        (0, "SECTION".into()),
        (2, "CLASSES".into()),
    ];
    for (name, cpp, entity) in [
        ("SPDSNOTE", "mcsDbObjectNote", true),
        ("SPDSDATACONTAINER", "mcsDbDataContainer", false),
    ] {
        pairs.extend([
            (0, "CLASS".into()),
            (1, name.into()),
            (2, cpp.into()),
            (3, "nanoCAD".into()),
            (90, "0".into()),
            (91, "1".into()),
            (280, "0".into()),
            (281, if entity { "1" } else { "0" }.into()),
        ]);
    }
    pairs.extend([
        (0, "ENDSEC".into()),
        (0, "SECTION".into()),
        (2, "ENTITIES".into()),
        (0, "ACAD_PROXY_ENTITY".into()),
        (5, "1F0".into()),
        (330, "1F".into()),
        (100, "AcDbEntity".into()),
        (8, "0".into()),
        (100, "AcDbProxyEntity".into()),
    ]);
    pairs.extend(body("498", true));
    pairs.extend([
        (0, "ENDSEC".into()),
        (0, "SECTION".into()),
        (2, "OBJECTS".into()),
        (0, "ACAD_PROXY_OBJECT".into()),
        (5, "1F1".into()),
        (330, "C".into()),
        (100, "AcDbProxyObject".into()),
    ]);
    let mut object = body("499", false);
    // The object names the second class.
    object[1].1 = "501".into();
    pairs.extend(object);
    pairs.extend([(0, "ENDSEC".into()), (0, "EOF".into())]);
    pairs
        .iter()
        .map(|(code, value)| format!("{code}\n{value}\n"))
        .collect::<String>()
        .into_bytes()
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn streams(data: &ProxyPayload, text: &ProxyPayload) -> ((Vec<u8>, u32), (Vec<u8>, u32)) {
    ((data.data(), data.bit_count), (text.data(), text.bit_count))
}

fn expected() -> ((Vec<u8>, u32), (Vec<u8>, u32)) {
    ((hex(DATA), DATA_BITS), (hex(TEXT), TEXT_BITS))
}

#[test]
fn proxy_entity_reads_its_string_stream_from_311_chunks() {
    let document = read(dxf());
    let proxy = document
        .entities()
        .find_map(|entity| match entity {
            EntityType::Extended(extended) => match &extended.data {
                ExtendedEntityData::Proxy(proxy) => Some(proxy.clone()),
                _ => None,
            },
            _ => None,
        })
        .expect("proxy entity read");
    assert_eq!(streams(&proxy.payload, &proxy.text_payload), expected());
}

#[test]
fn proxy_object_reads_its_string_stream_from_311_chunks() {
    let document = read(dxf());
    let proxy = document
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::ProxyObject(proxy) => Some(proxy.clone()),
            _ => None,
        })
        .expect("proxy object read");
    assert_eq!(streams(&proxy.payload, &proxy.text_payload), expected());
}

fn pairs(text: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| (c[0].trim().parse().unwrap_or(-1), c[1].trim().to_string()))
        .collect()
}

/// Groups of the first `record` after its `marker` subclass, without the
/// class number (91): the writer numbers the classes it writes.
fn proxy_body(text: &str, record: &str, marker: &str) -> Vec<(i32, String)> {
    let pairs = pairs(text);
    let start = pairs
        .iter()
        .position(|pair| *pair == (0, record.into()))
        .unwrap_or_else(|| panic!("{record}"));
    pairs[start + 1..]
        .iter()
        .take_while(|(code, _)| *code != 0)
        .skip_while(|pair| **pair != (100, marker.into()))
        .skip(1)
        .filter(|(code, _)| *code != 91)
        .cloned()
        .collect()
}

fn without_class(groups: Vec<(i32, String)>) -> Vec<(i32, String)> {
    groups.into_iter().filter(|(code, _)| *code != 91).collect()
}

#[test]
fn proxy_object_writes_its_string_stream_as_311_chunks_before_the_data() {
    let mut document = CadDocument::with_version(DxfVersion::AC1032);
    let handle = document.allocate_handle();
    let object = ProxyObject {
        handle,
        proxy_id: 499,
        class_id: 500,
        dwg_version: 33,
        maintenance_version: 378,
        payload: ProxyPayload::from_bits(&hex(DATA), DATA_BITS),
        text_payload: ProxyPayload::from_bits(&hex(TEXT), TEXT_BITS),
        ..Default::default()
    };
    document
        .objects
        .insert(handle, ObjectType::ProxyObject(Box::new(object)));
    let written = String::from_utf8(
        DxfWriter::new(&document)
            .with_version(DxfVersion::AC1032)
            .write_to_vec()
            .unwrap(),
    )
    .unwrap()
    .replace("\r\n", "\n");
    assert_eq!(
        proxy_body(&written, "ACAD_PROXY_OBJECT", "AcDbProxyObject"),
        without_class(body("499", false))
    );
}

#[test]
fn autocad_proxy_layout_survives_a_dxf_round_trip() {
    let document = read(dxf());
    let written = String::from_utf8(
        DxfWriter::new(&document)
            .with_version(DxfVersion::AC1032)
            .write_to_vec()
            .unwrap(),
    )
    .unwrap()
    .replace("\r\n", "\n");
    assert_eq!(
        proxy_body(&written, "ACAD_PROXY_ENTITY", "AcDbProxyEntity"),
        without_class(body("498", true)),
        "entity"
    );
    assert_eq!(
        proxy_body(&written, "ACAD_PROXY_OBJECT", "AcDbProxyObject"),
        without_class(body("499", false)),
        "object"
    );
}

#[test]
fn string_stream_appended_to_the_data_is_still_read() {
    // DXF written by acadrust before #1148: no `311`, the string stream
    // follows the data in the `310` chunks.
    let source = String::from_utf8(dxf()).unwrap().replace(
        &format!("311\n{TEXT}\n161\n{DATA_BITS}\n310\n{DATA}\n"),
        &format!("161\n{DATA_BITS}\n310\n{DATA}{TEXT}\n"),
    );
    assert!(!source.contains("311\n"), "fixture");
    let document = read(source.into_bytes());
    let entity = document
        .entities()
        .find_map(|entity| match entity {
            EntityType::Extended(extended) => match &extended.data {
                ExtendedEntityData::Proxy(proxy) => Some(proxy.clone()),
                _ => None,
            },
            _ => None,
        })
        .expect("proxy entity read");
    assert_eq!(
        streams(&entity.payload, &entity.text_payload),
        expected(),
        "entity"
    );
    let object = document
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::ProxyObject(proxy) => Some(proxy.clone()),
            _ => None,
        })
        .expect("proxy object read");
    assert_eq!(
        streams(&object.payload, &object.text_payload),
        expected(),
        "object"
    );
}
