//! A multi-line attribute definition written to a 2010 / 2013 DWG comes back with its text, its mask and each line's own extension dictionary.

use acadrust::entities::multileader::LineSpacingStyle;
use acadrust::entities::{AttachmentPoint, AttributeDefinition, AttributeEntity, EntityType, Insert, MText, MTextFlag};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::{Dictionary, Field, FieldList, ObjectType};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

const VERSIONS: [DxfVersion; 3] = [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032];

fn round_trip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap()
}

fn masked_mtext() -> MText {
    let mut m = MText::with_value("Default one\\PDefault two", Vector3::new(2.0, 3.0, 0.0));
    m.height = 2.5;
    m.rectangle_width = 30.0;
    m.line_spacing_style = LineSpacingStyle::Exactly;
    m.attachment_point = AttachmentPoint::TopLeft;
    m.background_fill_flags = 3;
    m.background_scale = 1.2;
    m
}

#[test]
fn a_multi_line_attribute_definition_and_its_mask_survive_a_write_and_read() {
    for version in VERSIONS {
        let mut doc = CadDocument::with_version(version);
        let mut record = BlockRecord::new("LABML");
        record.handle = doc.allocate_handle();
        record.block_entity_handle = doc.allocate_handle();
        record.block_end_handle = doc.allocate_handle();
        let block = record.handle;
        doc.block_records.add(record).unwrap();
        let mut def = AttributeDefinition::new("NOTE".into(), "Note".into(), "Default one\\PDefault two".into());
        def.common.owner_handle = block;
        def.insertion_point = Vector3::new(2.0, 3.0, 0.0);
        def.height = 2.5;
        def.is_multiline = true;
        def.mtext_flag = MTextFlag::ConstantMultiLine;
        def.line_count = 2;
        def.embedded_mtext = Some(Box::new(masked_mtext()));
        doc.add_entity(EntityType::AttributeDefinition(Box::new(def))).unwrap();
        let back = round_trip(&doc);
        let defs: Vec<_> = back.entities().filter_map(|e| if let EntityType::AttributeDefinition(a) = e { Some(a) } else { None }).collect();
        assert_eq!(defs.len(), 1, "{version:?}: one definition, not one per line");
        let d = defs[0];
        assert_eq!(d.tag, "NOTE", "{version:?}");
        assert!(d.is_multiline, "{version:?}");
        assert_eq!(d.mtext_flag, MTextFlag::ConstantMultiLine, "{version:?}");
        let m = d.embedded_mtext.as_ref().unwrap_or_else(|| panic!("{version:?}: the embedded MTEXT is gone"));
        assert_eq!(m.value, "Default one\\PDefault two", "{version:?}");
        assert_eq!(m.background_fill_flags, 3, "{version:?}: the mask");
        assert!((m.background_scale - 1.2).abs() < 1e-9, "{version:?}: the mask scale");
    }
}

/// The two lines of a multi-line attribute definition as BricsCAD writes them (COORD, COORD_002), each line with its own data (a field,
/// in a real file) in its own extension dictionary, and the first with the ACAD_MLATT record. Reading merges the lines; writing must give
/// every line its dictionary back.
fn data_lines(version: DxfVersion) -> CadDocument {
    use acadrust::objects::{XRecord, XRecordEntry};
    let mut doc = CadDocument::with_version(version);
    let mut record = BlockRecord::new("TB");
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let block = record.handle;
    doc.block_records.add(record).unwrap();
    let mut handles = Vec::new();
    for (n, (tag, text)) in [("COORD", "E 1"), ("COORD_002", "N 2")].into_iter().enumerate() {
        let mut def = AttributeDefinition::new(tag.into(), "p".into(), text.into());
        def.common.owner_handle = block;
        def.insertion_point = Vector3::new(0.0, -(n as f64) * 5.0, 0.0);
        def.height = 3.0;
        handles.push(doc.add_entity(EntityType::AttributeDefinition(Box::new(def))).unwrap());
    }
    let mut dictionaries = Vec::new();
    for (n, h) in handles.iter().enumerate() {
        let mut top = Dictionary::new();
        top.handle = doc.allocate_handle();
        top.owner = *h;
        top.hard_owner = true;
        let mut data = XRecord::named(format!("LINE{}", n + 1));
        data.handle = doc.allocate_handle();
        data.owner = top.handle;
        data.entries = vec![XRecordEntry::string(1, format!("line {}", n + 1))];
        top.add_entry("LINE_DATA", data.handle);
        doc.objects.insert(data.handle, ObjectType::XRecord(data));
        dictionaries.push(top);
    }
    let mut mlatt = XRecord::named("ACAD_MLATT");
    mlatt.handle = doc.allocate_handle();
    mlatt.owner = dictionaries[0].handle;
    mlatt.entries = vec![
        XRecordEntry::int16(70, 4),
        XRecordEntry::int16(70, 0),
        XRecordEntry::int16(70, 1),
        XRecordEntry::handle(340, handles[1]),
        XRecordEntry::double(40, 1.0),
        XRecordEntry::string(2, "COORD"),
        XRecordEntry::string(1, "Embedded Object"),
        XRecordEntry::point3d(10, 0.0, 0.0, 0.0),
        XRecordEntry::double(40, 3.0),
        XRecordEntry::double(41, 0.0),
        XRecordEntry::double(46, 0.0),
        XRecordEntry::int16(71, 1),
        XRecordEntry::int16(72, 5),
        XRecordEntry::string(1, "E 1\\PN 2"),
    ];
    dictionaries[0].add_entry("ACAD_MLATT", mlatt.handle);
    doc.objects.insert(mlatt.handle, ObjectType::XRecord(mlatt));
    for (top, h) in dictionaries.into_iter().zip(&handles) {
        if let Some(e) = doc.get_entity_mut(*h) {
            e.common_mut().extras_mut().xdictionary_handle = Some(top.handle);
        }
        doc.objects.insert(top.handle, ObjectType::Dictionary(top));
    }
    doc
}

/// The text of every LINE_DATA record reachable from an attribute definition's extension dictionary.
fn line_data(doc: &CadDocument) -> Vec<String> {
    use acadrust::objects::XRecordValue;
    let mut out = Vec::new();
    for e in doc.entities() {
        if let EntityType::AttributeDefinition(d) = e {
            let mut todo: Vec<_> = d.common.xdictionary_handle().into_iter().collect();
            let mut seen = std::collections::HashSet::new();
            while let Some(h) = todo.pop() {
                if !seen.insert(h) {
                    continue;
                }
                match doc.objects.get(&h) {
                    Some(ObjectType::Dictionary(dict)) => todo.extend(dict.entries.iter().map(|(_, v)| *v)),
                    Some(ObjectType::XRecord(r)) if r.name.starts_with("LINE") => {
                        out.extend(r.entries.iter().filter_map(|e| if let XRecordValue::String(s) = &e.value { Some(s.clone()) } else { None }))
                    }
                    _ => {}
                }
            }
        }
    }
    out.sort();
    out
}

#[test]
fn each_line_of_a_multi_line_attribute_definition_keeps_its_own_dictionary() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1027] {
        let once = round_trip(&data_lines(version));
        assert_eq!(once.entities().filter(|e| matches!(e, EntityType::AttributeDefinition(_))).count(), 1, "{version:?}: merged on read");
        assert_eq!(line_data(&once), ["line 1", "line 2"], "{version:?}: both lines' data after a read");
        let twice = round_trip(&once);
        assert_eq!(line_data(&twice), ["line 1", "line 2"], "{version:?}: after a write and read");
    }
}

fn dxf_round_trip(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(std::io::Cursor::new(bytes)).unwrap().read().unwrap()
}

/// The handles of the later lines' dictionaries kept in a first line's dictionary.
fn stashed(doc: &CadDocument) -> Vec<Handle> {
    doc.objects
        .values()
        .filter_map(|o| if let ObjectType::Dictionary(d) = o { Some(d) } else { None })
        .flat_map(|d| d.entries.iter().filter(|(k, _)| k.starts_with("ACAD_MLATT_LINE_")).map(|(_, h)| *h))
        .collect()
}

/// `dictionary` and what it owns, directly or not.
fn owned_tree(doc: &CadDocument, dictionary: Handle) -> Vec<Handle> {
    let mut tree = vec![dictionary];
    let mut n = 0;
    while n < tree.len() {
        let parent = tree[n];
        tree.extend(doc.objects.keys().copied().filter(|h| doc.object_owner(*h) == Some(parent)));
        n += 1;
    }
    tree
}

type WriteAndRead = fn(&CadDocument) -> CadDocument;

#[test]
fn a_save_as_r2018_keeps_no_per_line_dictionary_entries() {
    let writers: [(&str, WriteAndRead); 2] = [("DWG", round_trip), ("DXF", dxf_round_trip)];
    for (format, write_and_read) in writers {
        let mut doc = write_and_read(&data_lines(DxfVersion::AC1024));
        let entries = stashed(&doc);
        assert_eq!(entries.len(), 1, "{format}: the second line's dictionary is kept for a save before R2018");
        let gone = owned_tree(&doc, entries[0]);
        assert_eq!(gone.len(), 2, "{format}: the dictionary and its record");

        doc.version = DxfVersion::AC1032;
        let back = write_and_read(&doc);
        assert_eq!(stashed(&back), [], "{format}");
        for h in &gone {
            assert!(!back.objects.contains_key(h), "{format}: {h} is still there");
        }
        assert_eq!(line_data(&back), ["line 1"], "{format}: the first line's own data stays");

        // the caller's document keeps its entries
        assert_eq!(stashed(&doc), entries, "{format}");
        doc.version = DxfVersion::AC1024;
        assert_eq!(line_data(&write_and_read(&doc)), ["line 1", "line 2"], "{format}: saved before R2018 again");
    }
}

/// Saves that split nothing: a version with no per-line form, and an attribute that has only one line now.
#[test]
fn a_save_that_splits_nothing_keeps_no_per_line_dictionary_entries() {
    let read = round_trip(&data_lines(DxfVersion::AC1024));
    assert_eq!(stashed(&read).len(), 1);

    let mut old = read.clone();
    old.version = DxfVersion::AC1014;
    assert_eq!(stashed(&dxf_round_trip(&old)), [], "R14 DXF");

    let mut one_line = read;
    for e in one_line.entities_mut() {
        if let EntityType::AttributeDefinition(a) = e {
            a.is_multiline = false;
            a.embedded_mtext = None;
            a.mtext_flag = Default::default();
        }
    }
    assert_eq!(stashed(&round_trip(&one_line)), [], "DWG, one line");
    assert_eq!(stashed(&dxf_round_trip(&one_line)), [], "DXF, one line");
}

/// A block reference whose attribute's dictionary holds nothing but a later line's dictionary, which owns a field.
#[test]
fn a_save_as_r2018_leaves_no_empty_dictionary_and_no_listed_field_behind() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let record = {
        let mut r = BlockRecord::new("TB");
        r.handle = doc.allocate_handle();
        r.block_entity_handle = doc.allocate_handle();
        r.block_end_handle = doc.allocate_handle();
        r
    };
    doc.block_records.add(record).unwrap();
    let mut insert = Insert::new("TB", Vector3::new(0.0, 0.0, 0.0));
    insert.attributes.push(AttributeEntity::simple("COORD", "E 1"));
    let insert = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let attribute = match doc.get_entity(insert) {
        Some(EntityType::Insert(i)) => i.attributes[0].common.handle,
        _ => panic!("INSERT lost"),
    };
    let [main, line, field, list] = std::array::from_fn(|_| doc.allocate_handle());
    for (handle, owner, key, value) in [(main, attribute, "ACAD_MLATT_LINE_1", line), (line, main, "ACAD_FIELD", field)] {
        let mut d = Dictionary::new();
        d.handle = handle;
        d.owner = owner;
        d.add_entry(key, value);
        doc.objects.insert(handle, ObjectType::Dictionary(d));
    }
    doc.objects.insert(field, ObjectType::Field(Box::new(Field { handle: field, owner: line, ..Field::default() })));
    doc.objects.insert(list, ObjectType::FieldList(FieldList { handle: list, fields: vec![field], ..FieldList::default() }));
    if let Some(EntityType::Insert(i)) = doc.get_entity_mut(insert) {
        i.attributes[0].common.extras_mut().xdictionary_handle = Some(main);
    }

    let back = round_trip(&doc);
    for h in [main, line, field] {
        assert!(!back.objects.contains_key(&h), "{h} is still there");
    }
    match back.get_entity(insert) {
        Some(EntityType::Insert(i)) => assert_eq!(i.attributes[0].common.xdictionary_handle(), None),
        _ => panic!("INSERT lost"),
    }
    let listed = back.objects.values().any(|o| matches!(o, ObjectType::FieldList(l) if l.fields.contains(&field)));
    assert!(!listed, "the FIELDLIST still lists the field");
}
