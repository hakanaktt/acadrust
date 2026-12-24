//! A face of a solid with history that has a colour of its own leaves a node
//! `ACSH_SUBENT_COLOR_CLASS` (`AcDbShSubentColor`) in the history. The groups
//! are those AutoCAD 2025 writes, for an index and for a true colour.

use std::io::Cursor;

use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

const NAME: &str = "ACSH_SUBENT_COLOR_CLASS";
const NODE: &str = "100 AcDbEvalExpr;90 2;98 33;99 328;100 AcDbShHistoryNode;90 33;91 328;\
                    40 1;41 0;42 0;43 0;44 0;45 1;46 0;47 0;48 0;49 0;50 57.29577951308232;\
                    51 0;52 0;53 0;54 0;55 57.29577951308232;62 256;92 3;347 0;\
                    100 AcDbShSubentColor;90 33;91 328;";

fn dxf(doc: &CadDocument) -> String {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    let text = String::from_utf8(bytes).unwrap();
    text.lines()
        .map(|line| format!("{}\n", line.trim()))
        .collect()
}

/// The groups of the node after its own subclass mark, numbers in one
/// spelling.
fn own_groups(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let pairs: Vec<(&str, &str)> = lines.chunks(2).map(|pair| (pair[0], pair[1])).collect();
    let at = pairs
        .iter()
        .position(|pair| *pair == ("0", NAME))
        .expect("no colour node in the DXF");
    pairs[at + 1..]
        .iter()
        .take_while(|pair| pair.0 != "0")
        .skip_while(|pair| **pair != ("100", "AcDbShSubentColor"))
        .map(|(code, value)| match value.parse::<f64>() {
            Ok(number) => format!("{code} {number}"),
            _ => format!("{code} {value}"),
        })
        .collect()
}

/// A document read from a DXF with a colour node ending with `color`.
fn document(color: &str) -> CadDocument {
    let doc = CadDocument::with_version(DxfVersion::AC1032);
    let owner = doc.header.named_objects_dict_handle.value();
    let text = dxf(&doc);
    let (before, objects) = text.split_once("\n2\nOBJECTS\n").expect("no objects");
    let (objects, after) = objects.split_once("\n0\nENDSEC\n").expect("no end");
    let record: String = format!("{NODE}{color}")
        .split(';')
        .map(|group| group.split_once(' ').expect("a group"))
        .map(|(code, value)| format!("\n{code}\n{value}"))
        .collect();
    let text = format!(
        "{before}\n2\nOBJECTS\n{objects}\n0\n{NAME}\n5\nFF01\n330\n{owner:X}{record}\n0\nENDSEC\n{after}"
    );
    DxfReader::from_reader(Cursor::new(text.into_bytes()))
        .unwrap()
        .read()
        .unwrap()
}

fn keeps(color: &str) {
    let doc = document(color);
    let mut expected = vec!["100 AcDbShSubentColor", "90 33", "91 328"];
    expected.extend(color.split(';'));
    assert_eq!(own_groups(&dxf(&doc)), expected, "DXF");
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(own_groups(&dxf(&back)), expected, "DWG");
}

#[test]
fn a_face_with_an_index_colour_keeps_it() {
    keeps("92 1;93 65;290 1;63 1");
}

#[test]
fn a_face_with_a_true_colour_keeps_it() {
    keeps("92 2;93 4;290 1;63 150;421 686310");
}
