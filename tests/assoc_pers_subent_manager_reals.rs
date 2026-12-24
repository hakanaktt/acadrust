//! The persistent subentity manager of associative surfaces
//! (`AcDbAssocPersSubentManager`) records modelling steps: their ids, their
//! integers and, for a trim, two reals. The reals are kept in place in a DXF
//! and in a DWG. The record is the one AutoCAD 2025 writes for a plane
//! trimmed by a circle.

use std::io::Cursor;

use acadrust::objects::{AssociativeData, AssociativeObject, ObjectType};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

/// Head, one step (kind 8: four ids, 21 integers, two reals), then the ids.
const RECORD: &str = "2 3 0 2 2 1 8 0 4 2 0 2 1 21 0 0 0 1 3 0 2 8 0 0 1 1 1 0 0 0 0 1 1 \
                      1000000000 1001 2 -6.0 0.0 2 1 2 0 0";

const START: &str = "100\nAcDbAssocPersSubentManager\n";

/// The record's groups, as (code, value).
fn expected() -> Vec<(i32, f64)> {
    let value = |text: &str| {
        (
            if text.contains('.') { 40 } else { 90 },
            text.parse().unwrap(),
        )
    };
    let mut groups: Vec<_> = RECORD.split_whitespace().map(value).collect();
    groups.push((290, 0.0));
    groups
}

fn dxf(doc: &CadDocument) -> String {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    let text = String::from_utf8(bytes).unwrap();
    text.lines()
        .map(|line| format!("{}\n", line.trim()))
        .collect()
}

/// The groups of the manager in a DXF, up to the next object.
fn groups(text: &str) -> Vec<(i32, f64)> {
    let at = text.find(START).expect("no manager") + START.len();
    let lines: Vec<&str> = text[at..].lines().collect();
    lines
        .chunks(2)
        .take_while(|pair| pair[0] != "0")
        .map(|pair| (pair[0].parse().unwrap(), pair[1].parse().unwrap()))
        .collect()
}

/// A document read from a DXF that holds the record.
fn document() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut object =
        AssociativeObject::new("ACDBASSOCPERSSUBENTMANAGER", "AcDbAssocPersSubentManager");
    object.data = AssociativeData::PersSubentManager(Default::default());
    object.handle = doc.allocate_handle();
    object.owner = doc.header.named_objects_dict_handle;
    doc.objects
        .insert(object.handle, ObjectType::Associative(object));
    let text = dxf(&doc);
    let from = text.find(START).expect("no manager") + START.len();
    let held = groups(&text).len() * 2;
    let to = from
        + text[from..]
            .split_inclusive('\n')
            .take(held)
            .map(str::len)
            .sum::<usize>();
    let record: String = expected()
        .iter()
        .map(|(code, value)| match code {
            40 => format!("40\n{value:?}\n"),
            _ => format!("{code}\n{value}\n"),
        })
        .collect();
    let text = format!("{}{record}{}", &text[..from], &text[to..]);
    assert_eq!(groups(&text), expected(), "the test's own DXF");
    DxfReader::from_reader(Cursor::new(text.into_bytes()))
        .unwrap()
        .read()
        .unwrap()
}

#[test]
fn a_trim_step_keeps_its_reals_in_dxf() {
    assert_eq!(groups(&dxf(&document())), expected());
}

#[test]
fn a_trim_step_keeps_its_reals_in_dwg() {
    let bytes = DwgWriter::write_to_vec(&document()).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(groups(&dxf(&back)), expected());
}
