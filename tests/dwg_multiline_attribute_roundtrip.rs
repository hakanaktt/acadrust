//! A multi-line attribute definition written to a 2010 / 2013 DWG comes back with its text, its mask and each line's own extension dictionary.

use acadrust::entities::multileader::LineSpacingStyle;
use acadrust::entities::{AttachmentPoint, AttributeDefinition, EntityType, MText, MTextFlag};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, TableEntry};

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
        doc.add_entity(EntityType::AttributeDefinition(def)).unwrap();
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
    use acadrust::objects::{Dictionary, ObjectType, XRecord, XRecordEntry};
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
        handles.push(doc.add_entity(EntityType::AttributeDefinition(def)).unwrap());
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
            e.common_mut().xdictionary_handle = Some(top.handle);
        }
        doc.objects.insert(top.handle, ObjectType::Dictionary(top));
    }
    doc
}

/// The text of every LINE_DATA record reachable from an attribute definition's extension dictionary.
fn line_data(doc: &CadDocument) -> Vec<String> {
    use acadrust::objects::{ObjectType, XRecordValue};
    let mut out = Vec::new();
    for e in doc.entities() {
        if let EntityType::AttributeDefinition(d) = e {
            let mut todo: Vec<_> = d.common.xdictionary_handle.into_iter().collect();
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
