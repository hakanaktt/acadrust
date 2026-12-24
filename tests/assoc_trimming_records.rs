//! Records of a trimmed or filleted associative surface that were left out of
//! a DXF: the trimming path (`AcDbAssocTrimmingPathActionParam`), the trimming
//! body (`AcDbAssocTrimmingBodyActionParam`, a face parameter that keeps a
//! body of its own) and the action of the surface it stands for
//! (`AcDbAssocImpliedSurfaceOrSolidActionBody`). The groups are those AutoCAD
//! 2025 writes.

use std::io::Cursor;

use acadrust::entities::acis::primitives::build_box;
use acadrust::entities::AcisData;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

const PARAM: &str = "100 AcDbAssocActionParam;90 1;90 0;1 ";

fn dxf(doc: &CadDocument) -> String {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    let text = String::from_utf8(bytes).unwrap();
    text.lines()
        .map(|line| format!("{}\n", line.trim()))
        .collect()
}

/// The groups of the only object of that name, from its first subclass on;
/// numbers in one spelling.
fn groups(text: &str, name: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let pairs: Vec<(&str, &str)> = lines.chunks(2).map(|pair| (pair[0], pair[1])).collect();
    let at = pairs
        .iter()
        .position(|pair| *pair == ("0", name))
        .unwrap_or_else(|| panic!("no {name} in the DXF"));
    pairs[at + 1..]
        .iter()
        .take_while(|pair| pair.0 != "0")
        .skip_while(|pair| pair.0 != "100")
        .map(|(code, value)| match value.parse::<f64>() {
            Ok(number) if *code != "330" && *code != "360" => format!("{code} {number}"),
            _ => format!("{code} {value}"),
        })
        .collect()
}

type Group = (String, String);

/// `code value` groups separated by `;`.
fn parsed(record: &str) -> Vec<Group> {
    record
        .split(';')
        .map(|group| group.split_once(' ').expect("a group"))
        .map(|(code, value)| (code.to_string(), value.to_string()))
        .collect()
}

/// A document read from a DXF with one more object.
fn document(name: &str, record: &[Group]) -> CadDocument {
    let doc = CadDocument::with_version(DxfVersion::AC1032);
    let owner = doc.header.named_objects_dict_handle.value();
    let text = dxf(&doc);
    let (before, objects) = text.split_once("\n2\nOBJECTS\n").expect("no objects");
    let (objects, after) = objects.split_once("\n0\nENDSEC\n").expect("no end");
    let record: String = record
        .iter()
        .map(|(code, value)| format!("\n{code}\n{value}"))
        .collect();
    let text = format!(
        "{before}\n2\nOBJECTS\n{objects}\n0\n{name}\n5\nFF01\n330\n{owner:X}{record}\n0\nENDSEC\n{after}"
    );
    DxfReader::from_reader(Cursor::new(text.into_bytes()))
        .unwrap()
        .read()
        .unwrap()
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn keeps(name: &str, record: &str) {
    let doc = document(name, &parsed(record));
    let expected: Vec<&str> = record.split(';').collect();
    assert_eq!(groups(&dxf(&doc), name), expected, "DXF");
    assert_eq!(groups(&dxf(&through_dwg(&doc)), name), expected, "DWG");
}

#[test]
fn an_implied_surface_action_is_kept() {
    keeps(
        "ACDBASSOCIMPLIEDSURFACEORSOLIACTIONBODY",
        "100 AcDbAssocActionBody;90 2;100 AcDbAssocImpliedSurfaceOrSolidActionBody;90 0",
    );
}

#[test]
fn a_trimming_path_is_kept() {
    keeps(
        "ACDBASSOCTRIMMINGPATHACTIONPARAM",
        &format!(
            "{PARAM}TrimmingPath;100 AcDbAssocCompoundActionParam;90 0;90 0;90 0;\
             100 AcDbAssocPathActionParam;90 0;\
             100 AcDbAssocTrimmingPathActionParam;90 0;10 0;20 0;30 -1;90 1"
        ),
    );
}

#[test]
fn a_trimming_body_keeps_its_body_and_its_face() {
    let name = "ACDBASSOCTRIMMINGBODYACTIONPARAM";
    let sat = build_box([0.0, 0.0, 0.0], 2.0, 3.0, 4.0).to_sat_string();
    let head = format!(
        "{PARAM}TrimmingFace;100 AcDbAssocSingleDependencyActionParam;90 0;330 0;\
         100 AcDbAssocAsmBodyActionParam;90 0;290 1;70 1"
    );
    let tail =
        "100 AcDbAssocFaceActionParam;90 0;90 1;100 AcDbAssocTrimmingBodyActionParam;90 0;280 0";
    let mut record = parsed(&head);
    record.extend(
        AcisData::encode_sat(&sat)
            .lines()
            .map(|line| ("1".to_string(), line.to_string())),
    );
    record.extend(parsed(tail));
    let doc = document(name, &record);
    for (kind, doc) in [("DXF", &doc), ("DWG", &through_dwg(&doc))] {
        let found = groups(&dxf(doc), name);
        let lines = found.iter().filter(|group| group.starts_with("1 ")).count();
        assert!(lines > 10, "{kind}: the body has {lines} lines");
        let rest: Vec<&str> = found
            .iter()
            .enumerate()
            .filter(|(at, group)| *at < 4 || !group.starts_with("1 "))
            .map(|(_, group)| group.as_str())
            .collect();
        assert_eq!(
            rest,
            format!("{head};{tail}").split(';').collect::<Vec<_>>(),
            "{kind}"
        );
    }
}
