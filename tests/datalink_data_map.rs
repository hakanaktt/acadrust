//! An Excel data link keeps its data map (the `CUSTOMDATA` / `DATAMAP` key/value collection that
//! holds the connection string, the source date and the update options) through DXF and DWG.
//!
//! The drawing is synthetic: a DATALINK built here, with a data map in the form AutoCAD writes in
//! DXF (a count, then for each item its name and a value ending with `ACVALUE_END`).

#![expect(clippy::string_slice, reason = "a test that cuts a character fails, as an index or an unwrap does")]

use acadrust::objects::{ClassObject, ClassObjectData, DataLink, ObjectType};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

const CONNECTION: &str = "C:\\Data\\Quantities.xlsx!Sheet1";
/// 2026-11-01 12:00, as the 16 bytes of a SYSTEMTIME.
const SOURCE_DATE: &str = "EA070B00000001000C00000000000000";

/// The data map AutoCAD writes for an Excel link, one group code and value per entry.
fn data_map_pairs() -> Vec<(i32, String)> {
    let mut pairs = vec![(90, "3".to_string())];
    let item = |name: &str, value: Vec<(i32, &str)>| {
        let mut out = vec![(300, name.to_string()), (301, "DATAMAP_VALUE".to_string())];
        out.extend(value.into_iter().map(|(c, v)| (c, v.to_string())));
        out.extend([
            (94, "0".to_string()),
            (300, String::new()),
            (302, String::new()),
        ]);
        out.push((304, "ACVALUE_END".to_string()));
        out
    };
    pairs.extend(item(
        "ACEXCEL_CONNECTION_STRING",
        vec![(93, "2"), (90, "4"), (1, CONNECTION)],
    ));
    pairs.extend(item(
        "ACEXCEL_SOURCEDATE",
        vec![(93, "2"), (90, "8"), (92, "16"), (310, SOURCE_DATE)],
    ));
    pairs.extend(item(
        "ACEXCEL_UPDATEOPTIONS",
        vec![(93, "2"), (90, "1"), (91, "68943873")],
    ));
    pairs
}

/// A DXF with one Excel data link whose data map holds three items.
fn link_dxf() -> String {
    let mut document = CadDocument::new();
    let handle = document.allocate_handle();
    let mut object = ClassObject::new(ClassObjectData::DataLink(Box::new(DataLink {
        data_adapter: "AcExcel".to_string(),
        description: "Quantities".to_string(),
        connection_string: CONNECTION.to_string(),
        option: 2,
        update_option: 68943873,
        flags: 1,
        year: 2026,
        month: 11,
        day: 1,
        hour: 12,
        ..DataLink::default()
    })));
    object.handle = handle;
    object.owner = document.header.named_objects_dict_handle;
    document
        .objects
        .insert(handle, ObjectType::ClassObject(object));

    let text = String::from_utf8(DxfWriter::new(&document).write_to_vec().expect("write DXF"))
        .expect("ASCII DXF");
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let marker = format!("DATAMAP_BEGIN{eol}");
    let at = text
        .find(&marker)
        .expect("the data link is written with its data map block")
        + marker.len();
    let map: String = data_map_pairs()
        .iter()
        .map(|(c, v)| format!("{c:>3}{eol}{v}{eol}"))
        .collect();
    format!("{}{}{}", &text[..at], map, &text[at..])
}

fn read_dxf(text: &str) -> CadDocument {
    DxfReader::from_reader(Cursor::new(text.as_bytes().to_vec()))
        .expect("create DXF reader")
        .read()
        .expect("read DXF")
}

fn write_dxf(document: &CadDocument) -> String {
    String::from_utf8_lossy(&DxfWriter::new(document).write_to_vec().expect("write DXF"))
        .into_owned()
}

/// The data map of the written DXF is the one read: three items with their names and values.
fn assert_data_map(dxf: &str) {
    for name in [
        "ACEXCEL_CONNECTION_STRING",
        "ACEXCEL_SOURCEDATE",
        "ACEXCEL_UPDATEOPTIONS",
    ] {
        assert!(dxf.contains(name), "data map item {name} is lost");
    }
    assert_eq!(
        dxf.matches("DATAMAP_VALUE").count(),
        3,
        "three data map values"
    );
    assert!(dxf.contains(SOURCE_DATE), "the source date value is lost");
}

#[test]
fn dxf_keeps_the_data_map_of_a_data_link() {
    let source = link_dxf();
    assert_data_map(&source);
    assert_data_map(&write_dxf(&read_dxf(&source)));
}

#[test]
fn dwg_keeps_the_data_map_of_a_data_link() {
    let document = read_dxf(&link_dxf());
    let dwg = DwgWriter::write_to_vec(&document).expect("write DWG");
    let back = DwgReader::from_stream(Cursor::new(dwg))
        .read()
        .expect("read DWG");
    assert_data_map(&write_dxf(&back));
}

/// The data link written by `DwgWriter` from a DXF (option 2, as AutoCAD shows it) carries bit 8
/// of its DWG option, the bit that says its data map follows; the option read back is 2 again.
#[test]
fn dwg_option_carries_the_data_map_bit_only_with_a_map() {
    let link = |document: &CadDocument| {
        document
            .objects
            .values()
            .find_map(|object| match object {
                ObjectType::ClassObject(ClassObject {
                    data: ClassObjectData::DataLink(link),
                    ..
                }) => Some(link.clone()),
                _ => None,
            })
            .expect("the data link survives")
    };
    let from_dxf = read_dxf(&link_dxf());
    assert_eq!(link(&from_dxf).option & DataLink::HAS_DATA_MAP, 0);
    let dwg = DwgWriter::write_to_vec(&from_dxf).expect("write DWG");
    let back = DwgReader::from_stream(Cursor::new(dwg))
        .read()
        .expect("read DWG");
    assert_eq!(link(&back).option, 2, "the option shows without the bit");
    assert_eq!(
        link(&back).data_map.len(),
        3,
        "the map is read because the bit is set"
    );

    // Without a map, the bit is not written and nothing follows.
    let mut empty = from_dxf.clone();
    #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
    for object in empty.objects.values_mut() {
        if let ObjectType::ClassObject(ClassObject {
            data: ClassObjectData::DataLink(link),
            ..
        }) = object
        {
            link.data_map.clear();
            link.option |= DataLink::HAS_DATA_MAP;
        }
    }
    let dwg = DwgWriter::write_to_vec(&empty).expect("write DWG");
    let back = DwgReader::from_stream(Cursor::new(dwg))
        .read()
        .expect("read DWG");
    assert_eq!(link(&back).option, 2);
    assert!(link(&back).data_map.is_empty());
}

fn data_link(document: &CadDocument) -> DataLink {
    *(document
        .objects
        .values()
        .find_map(|object| match object {
            ObjectType::ClassObject(ClassObject {
                data: ClassObjectData::DataLink(link),
                ..
            }) => Some(link.clone()),
            _ => None,
        })
        .expect("a data link"))
}

/// The groups from `DATAMAP_BEGIN` to `DATAMAP_END` of a written DXF.
fn data_map_block(dxf: &str) -> &str {
    let start = dxf.find("DATAMAP_BEGIN").expect("DATAMAP_BEGIN");
    let end = dxf[start..].find("DATAMAP_END").expect("DATAMAP_END") + start;
    &dxf[start..end]
}

/// A pre-2007 DXF value has no `ACVALUE_END`: AutoCAD's own 2004 DXF writes each item as its
/// name (300), `DATAMAP_VALUE` (301), the type (90) and the value, and rejects the whole drawing
/// ("Premature end of object") when a `304 ACVALUE_END` follows.
#[test]
fn dxf_2004_data_map_items_have_no_value_end() {
    let mut document = read_dxf(&link_dxf());
    document.version = acadrust::types::DxfVersion::AC1018;
    let dxf = write_dxf(&document);
    let block = data_map_block(&dxf);
    assert_eq!(block.matches("DATAMAP_VALUE").count(), 3, "{block}");
    assert!(!block.contains("ACVALUE_END"), "{block}");
    // The data link keeps the 304 of its own update status, outside the map.
    let back = data_link(&read_dxf(&dxf));
    let names: Vec<&str> = back.data_map.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "ACEXCEL_CONNECTION_STRING",
            "ACEXCEL_SOURCEDATE",
            "ACEXCEL_UPDATEOPTIONS"
        ]
    );
    assert_eq!(back.data_map[0].value.text, CONNECTION);
    assert_eq!(back.data_map[2].value.numeric_value, 68943873.0);
}

/// A data map in the form AutoCAD writes in a 2004 DXF, without `ACVALUE_END`, reads every item.
#[test]
fn dxf_2004_data_map_without_value_end_reads_every_item() {
    const DATE_2004: &str = "0102030405060708";
    let mut document = read_dxf(&link_dxf());
    document.version = acadrust::types::DxfVersion::AC1018;
    let dxf = write_dxf(&document);
    let eol = if dxf.contains("\r\n") { "\r\n" } else { "\n" };
    let begin = dxf.find("DATAMAP_BEGIN").expect("DATAMAP_BEGIN") + "DATAMAP_BEGIN".len();
    let end = dxf[begin..].find("309").expect("DATAMAP_END") + begin;
    let end = dxf[..end].rfind(eol).expect("line start") + eol.len();
    let pairs = [
        (90, "3"),
        (300, "ACEXCEL_CONNECTION_STRING"),
        (301, "DATAMAP_VALUE"),
        (90, "4"),
        (1, CONNECTION),
        (300, "ACEXCEL_SOURCEDATE"),
        (301, "DATAMAP_VALUE"),
        (90, "8"),
        (92, "8"),
        (310, DATE_2004),
        (300, "ACEXCEL_UPDATEOPTIONS"),
        (301, "DATAMAP_VALUE"),
        (90, "1"),
        (91, "68943873"),
    ];
    let map: String = pairs
        .iter()
        .map(|(c, v)| format!("{c:>3}{eol}{v}{eol}"))
        .collect();
    let source = format!("{}{eol}{}{}", &dxf[..begin], map, &dxf[end..]);

    let link = data_link(&read_dxf(&source));
    assert_eq!(link.data_map.len(), 3, "{}", data_map_block(&source));
    assert_eq!(link.data_map[0].name, "ACEXCEL_CONNECTION_STRING");
    assert_eq!(link.data_map[0].value.text, CONNECTION);
    assert_eq!(link.data_map[1].name, "ACEXCEL_SOURCEDATE");
    assert_eq!(
        link.data_map[1].value.binary_value,
        [1, 2, 3, 4, 5, 6, 7, 8]
    );
    assert_eq!(link.data_map[2].name, "ACEXCEL_UPDATEOPTIONS");
    assert_eq!(link.data_map[2].value.numeric_value, 68943873.0);
}
