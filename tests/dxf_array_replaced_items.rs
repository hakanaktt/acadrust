//! An associative array whose items were replaced by other objects has a
//! second action, whose body lists those items. AutoCAD 2025 writes the
//! body's status under code 90, as the count and the places after it.

use std::io::Cursor;

use acadrust::objects::{
    AssocArrayActionBody, AssocArrayItem, AssocArrayModifyActionBody, AssociativeData,
    AssociativeObject, ObjectType,
};
use acadrust::types::Handle;
use acadrust::{CadDocument, DxfReader, DxfWriter};

const PLACES: [[i32; 3]; 2] = [[3, 0, 0], [3, 1, 0]];

fn drawing() -> (CadDocument, Handle) {
    let mut document = CadDocument::new();
    let handle = document.allocate_handle();
    let item = |location| AssocArrayItem {
        location,
        flags: 24,
        uses_default_transform: true,
        ..Default::default()
    };
    let mut object = AssociativeObject::new(
        "ACDBASSOCARRAYMODIFYACTIONBODY",
        "AcDbAssocArrayModifyActionBody",
    );
    object.handle = handle;
    object.owner = document.header.named_objects_dict_handle;
    object.data = AssociativeData::ArrayModifyActionBody(Box::new(AssocArrayModifyActionBody {
        body: AssocArrayActionBody {
            items: PLACES.map(item).to_vec(),
            ..Default::default()
        },
        status: 0,
        item_locations: PLACES.to_vec(),
    }));
    document
        .objects
        .insert(handle, ObjectType::Associative(object));
    (document, handle)
}

/// The groups after the record's last subclass marker, as (code, value).
fn groups(dxf: &str) -> Vec<(i32, i32)> {
    let lines: Vec<&str> = dxf.lines().map(str::trim).collect();
    let marker = lines
        .windows(2)
        .position(|pair| pair == ["100", "AcDbAssocArrayModifyActionBody"])
        .expect("the body is written");
    lines[marker + 2..]
        .chunks(2)
        .map_while(|pair| Some((pair[0].parse().ok()?, pair[1].parse().ok()?)))
        .take_while(|(code, _)| *code != 0)
        .collect()
}

fn written() -> (String, Handle) {
    let (document, handle) = drawing();
    let bytes = DxfWriter::new(&document).write_to_vec().unwrap();
    (String::from_utf8(bytes).unwrap(), handle)
}

/// What is read of the body when its status is under `code`.
fn places(code: &str) -> (i16, Vec<[i32; 3]>) {
    let (dxf, handle) = written();
    let dxf = dxf.replace("\r\n", "\n");
    let ending = |code| format!("AcDbAssocArrayModifyActionBody\n {code}\n     0\n 90\n");
    let start = dxf.rfind("AcDbAssocArrayModifyActionBody\n").unwrap();
    let rest = &dxf[start + ending(code).len()..];
    let text = format!("{}{}{rest}", &dxf[..start], ending(code));
    let document = DxfReader::from_reader(Cursor::new(text.into_bytes()))
        .unwrap()
        .read()
        .unwrap();
    let Some(ObjectType::Associative(object)) = document.objects.get(&handle) else {
        panic!("the body is gone");
    };
    let AssociativeData::ArrayModifyActionBody(body) = &object.data else {
        panic!("another kind of record");
    };
    (body.status, body.item_locations.clone())
}

#[test]
fn the_status_is_written_under_code_90() {
    let expected = [0, 2, 3, 0, 0, 3, 1, 0].map(|value| (90, value));
    assert_eq!(groups(&written().0), expected);
}

#[test]
fn a_body_as_autocad_writes_it_keeps_its_places() {
    assert_eq!(places("90"), (0, PLACES.to_vec()));
}

#[test]
fn a_body_with_the_status_under_code_70_is_still_read() {
    assert_eq!(places("70"), (0, PLACES.to_vec()));
}
