//! An annotative MTEXT in columns comes back whole from a save to R2007 or
//! older.
//!
//! Such a save keeps no annotative object: it stores one plain copy per
//! annotation scale (see `tests/annotative_recompose.rs`). It keeps no columns
//! either: each column of a copy is an MTEXT of its own on the copy's scale
//! layer, and the first one names the others, in order, in its ACAD extended
//! data (`ACAD_MTEXT_COLUMNS_BEGIN`, a null handle for an empty column). The
//! text frame is one closed polyline per column, named the same way
//! (`ACAD_MTEXT_TEXT_BORDERS_BEGIN`).
//!
//! Fixtures in `tests/fixtures/annotative-mtext-columns`, one drawing drawn
//! from scratch: one MTEXT on each of eleven layers, annotative at 1:1 and 1:2
//! but for `PLAIN`, which is not annotative.
//! - `annotative-columns-2018.dwg`: the drawing itself, with native columns.
//! - `annotative-columns-2007.dwg` / `.dxf`, `annotative-columns-2004.dwg`:
//!   saved to those formats.
//! - `annotative-columns-single-2007.dwg`: the same texts at 1:1 only, which a
//!   save stores in model space instead of in a block.

use acadrust::entities::{AttributeEntity, EntityType, Insert, MText};
use acadrust::fields::{self, FieldContext};
use acadrust::objects::{MTextContext, ObjectContextKind, ObjectType};
use acadrust::tables::BlockRecord;
use acadrust::types::{Handle, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};
use std::io::Cursor;

const DIR: &str = "tests/fixtures/annotative-mtext-columns";
const NATIVE: &str = "annotative-columns-2018.dwg";
const TWO_SCALES: [&str; 3] = [
    "annotative-columns-2007.dwg",
    "annotative-columns-2007.dxf",
    "annotative-columns-2004.dwg",
];
const ONE_SCALE: &str = "annotative-columns-single-2007.dwg";

/// Each annotative text's layer and contents. A down-save repeats in every
/// column the formats that reach it from the one before, so those of `FORMAT`
/// come back repeated.
const TEXTS: [(&str, &str); 10] = [
    ("SOFT", "VERTICAL CURVE"),
    ("BREAK", "ONE\\NTWO\\NTHREE"),
    (
        "FORMAT",
        "\\pxqc;AAA {\\C1;BBB }\\pxqc;{\\C1;CCC DDD }\\pxqc;{\\C1;EEE} FFF\\PGGG",
    ),
    ("RIGHT", "ONE TWO THREE FOUR FIVE SIX"),
    ("REVERSED", "ONE TWO THREE FOUR FIVE SIX"),
    ("UPRIGHT", "ONE TWO THREE FOUR FIVE SIX"),
    ("MANUAL", "ONE TWO THREE FOUR FIVE SIX SEVEN EIGHT"),
    ("EMPTY", "ONE\\NTWO"),
    ("FRAME", "VERTICAL CURVE"),
    ("FIELDS", "A 3 B\\NC 7 D"),
];

fn read_bytes(name: &str) -> Vec<u8> {
    std::fs::read(format!("{DIR}/{name}")).unwrap()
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

fn fixture(name: &str) -> CadDocument {
    if name.ends_with(".dxf") {
        read_dxf(read_bytes(name))
    } else {
        read_dwg(&read_bytes(name))
    }
}

/// The MTEXTs on `layer` or on one of its scale layers.
fn mtexts<'a>(doc: &'a CadDocument, layer: &str) -> Vec<&'a MText> {
    doc.entities()
        .filter_map(|entity| match entity {
            EntityType::MText(mtext) => Some(&**mtext),
            _ => None,
        })
        .filter(|mtext| mtext.common.layer.split(" @ ").next() == Some(layer))
        .collect()
}

fn contents<'a>(doc: &'a CadDocument, layer: &str) -> Vec<&'a str> {
    mtexts(doc, layer)
        .into_iter()
        .map(|mtext| mtext.value.as_str())
        .collect()
}

/// The one MTEXT of `layer`.
fn mtext<'a>(doc: &'a CadDocument, layer: &str) -> &'a MText {
    let found = mtexts(doc, layer);
    assert_eq!(found.len(), 1, "one text on {layer}");
    found[0]
}

/// The text's annotation contexts, in collection order: handle, scale name
/// and placement.
fn contexts<'a>(doc: &'a CadDocument, mtext: &MText) -> Vec<(Handle, String, &'a MTextContext)> {
    let dictionary = |handle: Handle| match doc.objects.get(&handle) {
        Some(ObjectType::Dictionary(dictionary)) => Some(dictionary),
        _ => None,
    };
    let collection = mtext
        .common
        .xdictionary_handle
        .and_then(dictionary)
        .and_then(|extension| extension.get("AcDbContextDataManager"))
        .and_then(dictionary)
        .and_then(|manager| manager.get("ACDB_ANNOTATIONSCALES"))
        .and_then(dictionary)
        .expect("annotation scales");
    collection
        .entries
        .iter()
        .map(|(_, leaf)| {
            let Some(ObjectType::ObjectContextData(context)) = doc.objects.get(leaf) else {
                panic!("{leaf:?} is an annotation context");
            };
            let Some(ObjectType::Scale(scale)) = doc.objects.get(&context.scale) else {
                panic!("the context names a scale");
            };
            let ObjectContextKind::MText(placement) = &context.kind else {
                panic!("an MTEXT context");
            };
            (*leaf, scale.name.clone(), placement)
        })
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn every_column_is_in_the_text() {
    for name in TWO_SCALES.into_iter().chain([ONE_SCALE]) {
        let doc = fixture(name);
        for (layer, expected) in TEXTS {
            assert_eq!(contents(&doc, layer), [expected], "{name}: {layer}");
            assert_eq!(mtext(&doc, layer).common.layer, layer, "{name}");
        }
    }
}

/// The same drawing saved as 2018 keeps the columns, so its contexts say
/// what each scale's placement is.
#[test]
fn each_scale_has_the_placement_it_has_in_a_2018_save() {
    let native = fixture(NATIVE);
    for name in TWO_SCALES.into_iter().chain([ONE_SCALE]) {
        let doc = fixture(name);
        for (layer, _) in TEXTS {
            let ours = contexts(&doc, mtext(&doc, layer));
            let theirs = contexts(&native, mtext(&native, layer));
            let scales = if name == ONE_SCALE { 1 } else { 2 };
            assert_eq!(ours.len(), scales, "{name}: {layer}");
            for ((_, scale, a), (_, native_scale, b)) in ours.iter().zip(&theirs) {
                let what = format!("{name}: {layer} at {scale}");
                assert_eq!(scale, native_scale, "{what}");
                assert_eq!(a.attachment, b.attachment, "{what}");
                assert!(
                    close(a.insertion.x, b.insertion.x) && close(a.insertion.y, b.insertion.y),
                    "{what}: insertion {:?}, natively {:?}",
                    a.insertion,
                    b.insertion
                );
                assert!(
                    close(a.rect_width, b.rect_width),
                    "{what}: width {}, natively {}",
                    a.rect_width,
                    b.rect_width
                );
                assert!(
                    close(a.rect_height, b.rect_height),
                    "{what}: height {}, natively {}",
                    a.rect_height,
                    b.rect_height
                );
                assert_eq!(a.column_type, b.column_type, "{what}");
                let (a, b) = (a.columns.as_ref().unwrap(), b.columns.as_ref().unwrap());
                assert_eq!(a.num_heights, b.num_heights, "{what}: columns");
                assert!(close(a.width, b.width), "{what}: column width");
                assert!(close(a.gutter, b.gutter), "{what}: gutter");
                assert_eq!(a.auto_height, b.auto_height, "{what}");
                assert_eq!(a.flow_reversed, b.flow_reversed, "{what}");
                // The last column takes what is left; its height is not kept.
                let set = |heights: &[f64]| heights.iter().rev().skip(1).copied().collect::<Vec<_>>();
                assert_eq!(set(&a.heights), set(&b.heights), "{what}: heights");
            }
            let (text, placement) = (mtext(&doc, layer), ours[0].2);
            assert_eq!(text.insertion_point, placement.insertion, "{name}: {layer}");
            assert_eq!(text.rectangle_width, placement.rect_width, "{name}: {layer}");
        }
    }
}

/// The handles of the copies are used again, so a name left in the extended
/// data would point to something else.
#[test]
fn a_text_names_no_entity_that_is_gone() {
    for name in TWO_SCALES.into_iter().chain([ONE_SCALE]) {
        let doc = fixture(name);
        for (layer, _) in TEXTS {
            for record in mtexts(&doc, layer)[0].common.extended_data.records() {
                for value in &record.values {
                    if let XDataValue::Handle(named) = value {
                        assert!(
                            matches!(doc.get_entity(*named), Some(EntityType::LwPolyline(_))),
                            "{name}: {layer} names {named:?}, which is no piece of it"
                        );
                    }
                }
            }
        }
    }
}

fn polylines(doc: &CadDocument) -> usize {
    doc.entities()
        .filter(|entity| matches!(entity, EntityType::LwPolyline(_)))
        .count()
}

#[test]
fn nothing_is_left_on_a_scale_layer() {
    for name in TWO_SCALES.into_iter().chain([ONE_SCALE]) {
        let doc = fixture(name);
        let mut left: Vec<&str> = doc
            .entities()
            .filter(|entity| !matches!(entity, EntityType::LwPolyline(_)))
            .map(|entity| entity.common().layer.as_str())
            .chain(doc.layers.iter().map(|layer| layer.name.as_str()))
            .filter(|layer| layer.contains(" @ "))
            .collect();
        // The frame of a text stored in place stays, with its layer.
        if name == ONE_SCALE {
            left.retain(|layer| *layer != "FRAME @ 1");
        }
        assert_eq!(left, Vec::<&str>::new(), "{name}");
    }
}

/// The frame's polylines are in the block of the copies: they go with it, and
/// the text has its frame as a property.
#[test]
fn the_text_frame_comes_back() {
    for name in TWO_SCALES {
        let doc = fixture(name);
        let framed = mtexts(&doc, "FRAME")[0];
        assert_eq!(framed.background_fill_flags & 0x10, 0x10, "{name}");
        assert!(close(framed.background_scale, 1.5), "{name}");
        assert_eq!(polylines(&doc), 0, "{name}: the frame is not a polyline too");
    }
    // Stored in place it is beside the text, one polyline per column.
    assert_eq!(polylines(&fixture(ONE_SCALE)), 2);
}

struct Context;

impl FieldContext for Context {
    fn now_julian(&self) -> f64 {
        2460000.0
    }
}

/// Each column has a field container of its own with that column's part of
/// the text; the text has one, with the fields of all its columns.
#[test]
fn a_field_in_any_column_is_a_field_of_the_text() {
    for name in TWO_SCALES.into_iter().chain([ONE_SCALE]) {
        let doc = fixture(name);
        let host = mtexts(&doc, "FIELDS")[0].common.handle;
        assert_eq!(
            fields::resolve(&doc, host, &Context).as_deref(),
            Some("A 3 B\\NC 7 D"),
            "{name}"
        );
    }
}

/// A text that is not annotative has no copies: its columns stay the texts
/// they are stored as.
#[test]
fn a_plain_text_keeps_its_columns_as_stored() {
    for name in TWO_SCALES.into_iter().chain([ONE_SCALE]) {
        let doc = fixture(name);
        let mut columns = contents(&doc, "PLAIN");
        columns.sort_unstable();
        assert_eq!(columns, ["CURVE", "VERTICAL "], "{name}");
    }
}

/// A sharded read decodes each model-space object in one shard; the columns of
/// a text have to be in the shard of the text.
#[test]
fn a_sharded_read_gives_the_same_texts() {
    for name in ["annotative-columns-2007.dwg", "annotative-columns-2004.dwg", ONE_SCALE] {
        let bytes = read_bytes(name);
        let single = read_dwg(&bytes);
        let mut shards = Vec::new();
        DwgReader::from_stream(Cursor::new(&bytes))
            .read_sharded(1, |shard| {
                shards.push(shard.document);
                Ok(())
            })
            .unwrap();
        assert!(shards.len() > 1, "{name} is read in several shards");
        for (layer, expected) in TEXTS {
            let mut found = Vec::new();
            for shard in &shards {
                for text in mtexts(shard, layer) {
                    assert_eq!(text.value, expected, "{name}: {layer}");
                    let handles = |doc: &CadDocument, text: &MText| {
                        contexts(doc, text)
                            .into_iter()
                            .map(|(leaf, scale, _)| (leaf, scale))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(
                        handles(shard, text),
                        handles(&single, mtext(&single, layer)),
                        "{name}: {layer} has the contexts of a single read"
                    );
                    found.push(text.common.handle);
                }
            }
            assert_eq!(found, [mtext(&single, layer).common.handle], "{name}: {layer}");
        }
    }
}

#[test]
fn a_save_keeps_the_whole_text() {
    let mut doc = fixture("annotative-columns-2007.dwg");
    for version in [DxfVersion::AC1021, DxfVersion::AC1032] {
        doc.version = version;
        let dwg = read_dwg(&DwgWriter::write_to_vec(&doc).unwrap());
        let dxf = read_dxf(DxfWriter::new(&doc).write_to_vec().unwrap());
        for (layer, expected) in TEXTS {
            for (format, back) in [("dwg", &dwg), ("dxf", &dxf)] {
                assert_eq!(contents(back, layer), [expected], "{version:?} {format}: {layer}");
                assert_eq!(contexts(back, mtext(back, layer)).len(), 2, "{version:?} {format}");
            }
        }
    }
}

/// The contents of the copies of `layer`'s text, which is still the INSERT it
/// is stored as.
fn stored_columns<'a>(doc: &'a CadDocument, layer: &str) -> Vec<&'a str> {
    let stored = doc
        .entities()
        .find_map(|entity| match entity {
            EntityType::Insert(insert) if insert.common.layer == layer => Some(insert),
            _ => None,
        })
        .expect("the text's place is still taken by its block");
    let mut columns: Vec<&str> = doc
        .entities_in_block(&stored.block_name)
        .filter_map(|entity| match entity {
            EntityType::MText(mtext) => Some(mtext.value.as_str()),
            _ => None,
        })
        .collect();
    columns.sort_unstable();
    columns
}

/// Two texts of one scale with no link between them are nothing the reader
/// can rebuild one text from: both stay where they are stored.
#[test]
fn columns_without_their_links_stay_as_stored() {
    let dxf = String::from_utf8(read_bytes("annotative-columns-2007.dxf")).unwrap();
    let doc = read_dxf(
        dxf.replace("ACAD_MTEXT_COLUMNS_", "ACAD_MTEXT_UNKNOWN_")
            .into_bytes(),
    );
    assert_eq!(
        stored_columns(&doc, "SOFT"),
        ["CURVE", "CURVE", "VERTICAL ", "VERTICAL "]
    );
}

/// A column that names columns itself is no column of a text either.
#[test]
fn a_column_that_names_another_stays_as_stored() {
    const LINKS: &str = "1000\nACAD_MTEXT_COLUMNS_BEGIN\n1070\n    47\n1070\n     3\n";
    const LINKS_END: &str = "1000\nACAD_MTEXT_COLUMNS_END\n";
    const LAYOUT_END: &str = "ACAD_MTEXT_COLUMN_INFO_END\n";
    let dxf = String::from_utf8(read_bytes("annotative-columns-2007.dxf")).unwrap();
    let dxf = dxf.replace("\r\n", "\n");
    // The first text of three columns names its second one only, and that one
    // names the third.
    let (before, rest) = dxf.split_once(LINKS).unwrap();
    let (named, rest) = rest.split_once(LINKS_END).unwrap();
    let (_, named) = named.split_once("1005\n").unwrap();
    let (second, third) = named.split_once("1005\n").unwrap();
    let second_column = format!("MTEXT\n  5\n{second}");
    let (between, rest) = rest.split_once(&second_column).unwrap();
    let (layout, rest) = rest.split_once(LAYOUT_END).unwrap();
    let changed = [
        [before, LINKS, "1005\n", second, LINKS_END, between, &second_column, layout].concat(),
        [LAYOUT_END, LINKS, "1005\n", third, LINKS_END, rest].concat(),
    ]
    .concat();
    let doc = read_dxf(changed.into_bytes());
    assert_eq!(
        stored_columns(&doc, "BREAK"),
        ["ONE\\P", "ONE\\P", "THREE", "THREE", "TWO\\P", "TWO\\P"]
    );
}

/// A name in the extended data that is no column moves nothing to another
/// shard: a block reference has its attributes with it.
#[test]
fn a_sharded_read_keeps_what_is_no_column() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1021);
    let mut block = BlockRecord::new("TITLE");
    block.handle = doc.allocate_handle();
    doc.block_records.add(block).unwrap();
    let mut title = Insert::new("TITLE", Vector3::ZERO);
    title
        .attributes
        .push(AttributeEntity::new("BY".into(), "JD".into()));
    let title = doc.add_entity(EntityType::Insert(Box::new(title))).unwrap();
    let mut text = MText::with_value("ONE", Vector3::ZERO);
    let mut record = ExtendedDataRecord::new("ACAD");
    record.add_value(XDataValue::String("ACAD_MTEXT_COLUMNS_BEGIN".into()));
    record.add_value(XDataValue::Integer16(47));
    record.add_value(XDataValue::Integer16(2));
    record.add_value(XDataValue::Handle(title));
    record.add_value(XDataValue::String("ACAD_MTEXT_COLUMNS_END".into()));
    text.common.extended_data.add_record(record);
    doc.add_entity(EntityType::MText(Box::new(text))).unwrap();
    let other = MText::with_value("TWO", Vector3::ZERO);
    doc.add_entity(EntityType::MText(Box::new(other))).unwrap();

    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let mut shards = 0;
    let mut attributes = Vec::new();
    DwgReader::from_stream(Cursor::new(&bytes))
        .read_sharded(1, |shard| {
            shards += 1;
            if let Some(EntityType::Insert(title)) = shard.document.get_entity(title) {
                attributes.extend(title.attributes.iter().map(|by| by.get_value().to_owned()));
            }
            Ok(())
        })
        .unwrap();
    assert_eq!((shards, attributes), (3, vec!["JD".to_owned()]));
}

/// A 2018 save keeps the columns of an annotative MTEXT in its annotation
/// contexts alone. The text read from it has them.
#[test]
fn a_2018_save_gives_the_text_its_columns() {
    let doc = fixture(NATIVE);
    for (layer, _) in TEXTS {
        let text = mtext(&doc, layer);
        let columns = &text.column_data;
        assert_ne!(columns.column_type, 0, "{layer}");
        let of_a_scale = contexts(&doc, text).into_iter().any(|(_, _, placement)| {
            let Some(theirs) = &placement.columns else {
                return false;
            };
            placement.column_type == i32::from(columns.column_type)
                && theirs.num_heights == columns.column_count
                && close(theirs.width, columns.width)
                && close(theirs.gutter, columns.gutter)
                && theirs.auto_height == columns.auto_height
                && theirs.flow_reversed == columns.flow_reversed
                && theirs.heights == columns.heights
                && close(placement.rect_width, text.rectangle_width)
        });
        assert!(of_a_scale, "{layer}: {columns:?}");
    }
}
