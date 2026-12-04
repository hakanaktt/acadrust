//! A DWG written for an older version than the records a document holds
//! must still name every record it writes from that record's owner.
//!
//! - An R2000 write drops `ACAD_TABLESTYLE` and its table styles. What a
//!   dropped style owns (its extension dictionary and the records in it)
//!   must go with it, not be written naming an owner the file lacks.
//! - A `SUN` belongs to a viewport only from R2007; before that no viewport
//!   names it, so it is left out.

use std::io::Cursor;

use acadrust::objects::{ClassObject, ClassObjectData, Dictionary, ObjectType, Sun, XRecord};
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion};

const OLDER: [DxfVersion; 2] = [DxfVersion::AC1015, DxfVersion::AC1018];

fn dwg_roundtrip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("DWG write");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("DWG read")
}

/// The handle of the document's first table style.
fn table_style(doc: &CadDocument) -> Handle {
    let mut styles: Vec<Handle> = doc
        .objects
        .iter()
        .filter(|(_, object)| matches!(object, ObjectType::TableStyle(_)))
        .map(|(handle, _)| *handle)
        .collect();
    styles.sort();
    *styles.first().expect("the default table style")
}

/// Gives the table style an extension dictionary holding one XRECORD and
/// returns the dictionary's and the record's handles.
fn add_table_style_xdictionary(doc: &mut CadDocument) -> (Handle, Handle) {
    let style = table_style(doc);
    let mut dictionary = Dictionary::new();
    dictionary.handle = doc.allocate_handle();
    dictionary.owner = style;
    let mut record = XRecord::new();
    record.handle = doc.allocate_handle();
    record.owner = dictionary.handle;
    dictionary.add_entry("NOTE", record.handle);
    let handles = (dictionary.handle, record.handle);
    doc.objects
        .insert(dictionary.handle, ObjectType::Dictionary(dictionary));
    doc.objects
        .insert(record.handle, ObjectType::XRecord(record));
    handles
}

/// Adds a SUN owned by the active viewport record and returns its handle.
fn add_viewport_sun(doc: &mut CadDocument) -> Handle {
    let viewport = doc.vports.iter().next().expect("a viewport").handle;
    let mut sun = ClassObject::new(ClassObjectData::Sun(Sun::default()));
    sun.handle = doc.allocate_handle();
    sun.owner = viewport;
    let handle = sun.handle;
    doc.objects.insert(handle, ObjectType::ClassObject(sun));
    handle
}

fn is_sun(object: &ObjectType) -> bool {
    matches!(
        object,
        ObjectType::ClassObject(value) if matches!(value.data, ClassObjectData::Sun(_))
    )
}

#[test]
fn an_r2000_write_leaves_out_what_a_dropped_table_style_owns() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1015);
    let (dictionary, record) = add_table_style_xdictionary(&mut doc);
    let read = dwg_roundtrip(&doc);
    assert!(
        !read
            .objects
            .values()
            .any(|object| matches!(object, ObjectType::TableStyle(_))),
        "an R2000 file has no table styles"
    );
    assert!(
        !read.objects.contains_key(&dictionary),
        "the dropped style's extension dictionary is still written"
    );
    assert!(
        !read.objects.contains_key(&record),
        "the record in the dropped style's extension dictionary is still written"
    );
}

#[test]
fn an_r2004_write_keeps_the_table_style_and_what_it_owns() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1018);
    let (dictionary, record) = add_table_style_xdictionary(&mut doc);
    let read = dwg_roundtrip(&doc);
    assert!(read.objects.contains_key(&dictionary));
    assert!(read.objects.contains_key(&record));
}

#[test]
fn a_write_before_r2007_leaves_out_viewport_suns() {
    for version in OLDER {
        let mut doc = CadDocument::with_version(version);
        add_viewport_sun(&mut doc);
        let read = dwg_roundtrip(&doc);
        let suns = read
            .objects
            .values()
            .filter(|object| is_sun(object))
            .count();
        assert_eq!(suns, 0, "{version:?}");
    }
}

#[test]
fn a_write_from_r2007_keeps_viewport_suns() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let sun = add_viewport_sun(&mut doc);
    let read = dwg_roundtrip(&doc);
    assert!(read.objects.get(&sun).is_some_and(is_sun));
}
