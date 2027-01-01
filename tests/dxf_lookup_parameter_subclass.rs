//! AutoCAD spells two parts of a dynamic block's lookup with a capital U: the subclass markers of a
//! BLOCKLOOKUPPARAMETER and a BLOCKLOOKUPGRIP are `AcDbBlockLookUpParameter` and `AcDbBlockLookUpGrip`. It refuses a
//! whole DXF with the other spelling ("Class separator for class AcDbBlockLookUpParameter expected"). The names in
//! the CLASSES section, and the action's marker, have a small u.

use acadrust::objects::{
    BlockGrip, BlockLookupParameter, DynamicBlockData, DynamicBlockObject, ObjectType,
};
use acadrust::tables::BlockRecord;
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

fn pairs(bytes: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines
        .as_chunks::<2>().0.iter()
        .map(|c| (c[0].to_string(), c[1].to_string()))
        .collect()
}

/// The groups of the first record of this kind.
fn record(bytes: &[u8], kind: &str) -> Vec<(String, String)> {
    let all = pairs(bytes);
    let start = all
        .iter()
        .position(|p| p.0 == "0" && p.1 == kind)
        .expect("the record is written");
    let rest = &all[start + 1..];
    let end = rest.iter().position(|p| p.0 == "0").unwrap_or(rest.len());
    rest[..end].to_vec()
}
fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn add_object(doc: &mut CadDocument, owner: Handle, name: &str, data: DynamicBlockData) -> Handle {
    let class = if name == "BLOCKLOOKUPGRIP" {
        "AcDbBlockLookupGrip"
    } else {
        "AcDbBlockLookupParameter"
    };
    let handle = doc.allocate_handle();
    let mut object = DynamicBlockObject::new(name, class);
    object.handle = handle;
    object.owner = owner;
    object.data = data;
    doc.objects.insert(handle, ObjectType::DynamicBlock(object));
    handle
}

/// A block with a lookup parameter and its grip; the parameter's handle.
fn lookup_block() -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut record = BlockRecord::new("Nut");
    record.handle = doc.allocate_handle();
    let definition = record.handle;
    doc.block_records.add(record).unwrap();
    let owner = doc.ensure_extension_dictionary(definition);
    let parameter = BlockLookupParameter {
        index: 7,
        lookup_name: "Size".into(),
        lookup_description: "the size of the nut".into(),
        ..Default::default()
    };
    let handle = add_object(
        &mut doc,
        owner,
        "BLOCKLOOKUPPARAMETER",
        DynamicBlockData::LookupParameter(Box::new(parameter)),
    );
    let grip = DynamicBlockData::LookupGrip(BlockGrip::default());
    add_object(&mut doc, owner, "BLOCKLOOKUPGRIP", grip);
    (doc, handle)
}

fn markers(bytes: &[u8], kind: &str) -> Vec<String> {
    record(bytes, kind)
        .into_iter()
        .filter(|p| p.0 == "100")
        .map(|p| p.1)
        .collect()
}

fn check_parameter(doc: &CadDocument, handle: Handle) {
    let Some(ObjectType::DynamicBlock(object)) = doc.objects.get(&handle) else {
        panic!("the parameter is lost");
    };
    let DynamicBlockData::LookupParameter(p) = &object.data else {
        panic!("read as {:?}", object.data);
    };
    assert_eq!(p.index, 7);
    assert_eq!(p.lookup_name, "Size");
    assert_eq!(p.lookup_description, "the size of the nut");
}

#[test]
fn the_parameter_has_autocads_marker() {
    let bytes = DxfWriter::new(&lookup_block().0).write_to_vec().unwrap();
    let markers = markers(&bytes, "BLOCKLOOKUPPARAMETER");
    assert_eq!(markers.last().unwrap(), "AcDbBlockLookUpParameter");
}

#[test]
fn the_grip_has_autocads_marker() {
    let bytes = DxfWriter::new(&lookup_block().0).write_to_vec().unwrap();
    let markers = markers(&bytes, "BLOCKLOOKUPGRIP");
    assert_eq!(markers.last().unwrap(), "AcDbBlockLookUpGrip");
}

/// AutoCAD's spelling, and that of the files written before.
#[test]
fn both_spellings_are_read() {
    let (doc, handle) = lookup_block();
    let text = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
    // group 100 only: the class names of the CLASSES section stay
    let spelled = |parameter: &str, grip: &str| {
        let mut lines: Vec<&str> = text.lines().collect();
        for pair in lines.as_chunks_mut::<2>().0 {
            if pair[0].trim() == "100" {
                match pair[1] {
                    "AcDbBlockLookUpParameter" | "AcDbBlockLookupParameter" => pair[1] = parameter,
                    "AcDbBlockLookUpGrip" | "AcDbBlockLookupGrip" => pair[1] = grip,
                    _ => {}
                }
            }
        }
        lines.join("\n").into_bytes()
    };
    let old = spelled("AcDbBlockLookupParameter", "AcDbBlockLookupGrip");
    check_parameter(&read(old), handle);
    let read_back = read(spelled("AcDbBlockLookUpParameter", "AcDbBlockLookUpGrip"));
    check_parameter(&read_back, handle);
    // and written again it is still AutoCAD's
    let again = DxfWriter::new(&read_back).write_to_vec().unwrap();
    assert_eq!(
        markers(&again, "BLOCKLOOKUPPARAMETER").last().unwrap(),
        "AcDbBlockLookUpParameter"
    );
}
