//! A binary proxy of an application's class is saved under its class (#1150).
//!
//! A DXF saved while an application is not loaded holds that application's
//! records as `ACAD_PROXY_ENTITY` / `ACAD_PROXY_OBJECT` with their class
//! bodies (`70 0`). AutoCAD writes them to a DWG under their class number,
//! without the proxy fields, and the application finds its records again. The
//! writer kept them as proxies (types 498 / 499), which it does not. Read back,
//! such a record is opaque, and a DXF save has to carry it as a proxy again:
//! an opaque object read from a DWG used to be left out of the DXF.

use acadrust::{
    entities::{EntityType, ExtendedEntityData},
    objects::{ObjectType, ProxyPayload},
    CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle,
};
use std::fmt::Write;
use std::io::Cursor;

const ENTITY: u64 = 0x1F0;
const OBJECT: u64 = 0x1F1;
/// A second object, which refers to the first (that one to the entity).
const HOLDER: u64 = 0x1F2;
const TEXT: [u8; 3] = [0xC0, 0xA1, 0xB2];
const DATA: [u8; 5] = [0x12, 0x34, 0x56, 0x78, 0x9A];

/// An AC1032 DXF of `application` with one proxy entity and two proxy objects
/// of its classes, whose data was filed by DWG version `filed`, in DXF format
/// when `from_dxf` is 1.
fn dxf(application: &str, filed: i32, from_dxf: i32) -> CadDocument {
    let mut text = String::from("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$HANDSEED\n5\n400\n0\nENDSEC\n0\nSECTION\n2\nCLASSES\n");
    for (name, cpp, entity) in [("SPDSNOTE", "mcsDbObjectNote", 1), ("SPDSDATACONTAINER", "mcsDbDataContainer", 0)] {
        write!(text, "0\nCLASS\n1\n{name}\n2\n{cpp}\n3\n{application}\n90\n0\n91\n1\n280\n0\n281\n{entity}\n").unwrap();
    }
    let streams = "162\n24\n311\nC0A1B2\n161\n40\n310\n123456789A\n";
    let version = format!("71\n{filed}\n97\n0\n70\n{from_dxf}\n");
    write!(
        text,
        "0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nACAD_PROXY_ENTITY\n5\n1F0\n330\n1F\n100\nAcDbEntity\n8\n0\n\
         100\nAcDbProxyEntity\n90\n498\n91\n500\n{version}160\n8\n310\n0800000000000000\n{streams}94\n0\n\
         0\nENDSEC\n0\nSECTION\n2\nOBJECTS\n"
    )
    .unwrap();
    for (handle, reference) in [("1F1", "1F0"), ("1F2", "1F1")] {
        write!(
            text,
            "0\nACAD_PROXY_OBJECT\n5\n{handle}\n330\nC\n100\nAcDbProxyObject\n90\n499\n91\n501\n{version}{streams}330\n{reference}\n94\n0\n"
        )
        .unwrap();
    }
    text += "0\nENDSEC\n0\nEOF\n";
    DxfReader::from_reader(Cursor::new(text.into_bytes())).unwrap().read().unwrap()
}

fn dwg(doc: &CadDocument) -> CadDocument {
    DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(doc).unwrap())).read().unwrap()
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    DxfReader::from_reader(Cursor::new(DxfWriter::new(doc).write_to_vec().unwrap())).unwrap().read().unwrap()
}

/// The DWG bytes the opaque record `handle` is kept as, with its class name.
fn opaque(doc: &CadDocument, handle: u64) -> Option<(String, Vec<u8>)> {
    let handle = Handle::new(handle);
    if let Some(EntityType::Unknown(entity)) = doc.get_entity(handle) {
        return Some((entity.dxf_name.clone(), entity.raw_dwg_data.clone()?));
    }
    match doc.objects.get(&handle) {
        Some(ObjectType::Unknown { type_name, raw_dwg_data, .. }) => Some((type_name.clone(), raw_dwg_data.clone()?)),
        _ => None,
    }
}

/// Class name, data, string stream and references of the proxy `handle`.
fn proxy(doc: &CadDocument, handle: u64) -> Option<(String, ProxyPayload, ProxyPayload, Vec<u64>)> {
    let handle = Handle::new(handle);
    let (class_id, data, text, references) = match (doc.get_entity(handle), doc.objects.get(&handle)) {
        (Some(EntityType::Extended(entity)), _) => match &entity.data {
            ExtendedEntityData::Proxy(proxy) => (proxy.class_id, &proxy.payload, &proxy.text_payload, &proxy.object_ids),
            _ => return None,
        },
        (_, Some(ObjectType::ProxyObject(proxy))) => (proxy.class_id, &proxy.payload, &proxy.text_payload, &proxy.object_ids),
        _ => return None,
    };
    let class = doc.classes.iter().find(|class| i32::from(class.class_number) == class_id)?;
    Some((class.dxf_name.clone(), data.clone(), text.clone(), references.iter().map(|r| r.handle.value()).collect()))
}

const RECORDS: [(u64, &str); 3] = [(ENTITY, "SPDSNOTE"), (OBJECT, "SPDSDATACONTAINER"), (HOLDER, "SPDSDATACONTAINER")];

#[test]
fn a_proxy_filed_by_the_saved_version_is_written_under_its_class() {
    let once = dwg(&dxf("nanoCAD", 33, 0));
    let twice = dwg(&once);
    for (handle, class) in RECORDS {
        let record = opaque(&once, handle).unwrap_or_else(|| panic!("{class} {handle:X}: still a proxy"));
        assert_eq!(record.0, class);
        assert_eq!(opaque(&twice, handle), Some(record), "{class} {handle:X}: changed by a second save");
    }
}

#[test]
fn the_record_goes_back_to_dxf_as_the_same_proxy() {
    let source = dxf("nanoCAD", 33, 0);
    let back = through_dxf(&dwg(&source));
    for (handle, class) in RECORDS {
        let record = proxy(&back, handle).unwrap_or_else(|| panic!("{class} {handle:X}: lost in DXF"));
        assert_eq!(Some(&record), proxy(&source, handle).as_ref(), "{class} {handle:X}");
        assert_eq!((record.1.data(), record.1.bit_count), (DATA.to_vec(), 40));
        assert_eq!((record.2.data(), record.2.bit_count), (TEXT.to_vec(), 24));
    }
}

#[test]
fn an_opaque_object_a_dxf_leaves_out_is_reported() {
    let mut doc = dwg(&dxf("nanoCAD", 33, 0));
    assert!(DxfWriter::new(&doc).omitted_opaque_objects().is_empty());
    // The entity goes, and with it what refers to it: the first object, then
    // the second, which refers to the first.
    doc.remove_entity(Handle::new(ENTITY)).unwrap();
    let omitted: Vec<_> = DxfWriter::new(&doc).omitted_opaque_objects().iter().map(|o| o.handle.value()).collect();
    assert_eq!(omitted, [OBJECT, HOLDER]);
    let back = through_dxf(&doc);
    assert!(proxy(&back, OBJECT).is_none() && proxy(&back, HOLDER).is_none());
}

#[test]
fn other_proxies_stay_proxies() {
    for (case, source) in [
        ("filed by another version", dxf("nanoCAD", 31, 0)),
        ("data in DXF format", dxf("nanoCAD", 33, 1)),
        ("a class of the CAD program", dxf("ObjectDBX Classes", 33, 0)),
    ] {
        let back = dwg(&source);
        for (handle, class) in RECORDS {
            assert_eq!(proxy(&back, handle).map(|record| record.0).as_deref(), Some(class), "{case}: {handle:X}");
        }
    }
}
