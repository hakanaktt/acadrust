//! What AutoLISP's `vlax-ldata-put` keeps in a drawing is an object of the class vlo_VL (DXF name VLO-VL): 90 is
//! -64512, 91 the length of the text, 92 the number of values, then the values (40 a real, 340 an object), the last
//! first, and 300 the text, which names a value by its number: `(1 (&VLO-R . 0) "text")`.

use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

type Groups = Vec<(i32, String)>;

fn read_dxf(text: &str) -> CadDocument {
    DxfReader::from_reader(Cursor::new(text.as_bytes().to_vec()))
        .unwrap()
        .read()
        .unwrap()
}

fn dxf(document: &CadDocument) -> String {
    let bytes = DxfWriter::new(document).write_to_vec().unwrap();
    String::from_utf8(bytes).unwrap()
}

fn through_dwg(document: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(document).expect("the drawing is written");
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

/// The object as AutoCAD 2025 writes it, of `(vlax-ldata-put "MYDICT" "K1" (list 1.5 (entlast) 2.5 "a"))` where the
/// last object is the layer 0 of a new drawing.
fn wanted(layer: &str) -> Groups {
    let text = "((&VLO-R . 0) (&VLO-E . 1) (&VLO-R . 2) \"a\")";
    vec![
        (90, "-64512".into()),
        (91, text.len().to_string()),
        (92, "3".into()),
        (40, "2.5".into()),
        (340, layer.into()),
        (40, "1.5".into()),
        (300, text.into()),
    ]
}

/// A drawing with the object in a dictionary of its own, and the handle of its layer 0.
fn drawing() -> (CadDocument, String) {
    let document = CadDocument::with_version(DxfVersion::AC1032);
    let layer = format!("{:X}", document.layers.get("0").unwrap().handle.value());
    let root = format!("{:X}", document.header.named_objects_dict_handle.value());
    let mut lines: Vec<String> = dxf(&document).lines().map(str::to_string).collect();
    let mut add = |after: &dyn Fn(&[String], usize) -> bool, text: Vec<(i32, String)>| {
        let place = (0..lines.len()).step_by(2).find(|i| after(&lines, *i));
        let place = place.expect("the place in the file") + 2;
        let pairs = text.into_iter().flat_map(|(code, v)| [code.to_string(), v]);
        lines.splice(place..place, pairs);
    };
    let pair = |code: i32, value: &str| (code, value.to_string());
    // The class, the dictionary with its entry in the root dictionary, and the object.
    let class = vec![
        pair(0, "CLASS"),
        pair(1, "VLO-VL"),
        pair(2, "vlo_VL"),
        pair(3, "VL|AutoLISP based application"),
        pair(90, "129"),
        pair(91, "1"),
        pair(280, "0"),
        pair(281, "0"),
    ];
    add(
        &|lines, i| lines[i].trim() == "2" && lines[i + 1] == "CLASSES",
        class,
    );
    let mut objects = vec![
        pair(0, "DICTIONARY"),
        pair(5, "F00"),
        pair(330, &root),
        pair(100, "AcDbDictionary"),
        pair(281, "1"),
        pair(3, "K1"),
        pair(350, "F01"),
        pair(0, "VLO-VL"),
        pair(5, "F01"),
        pair(102, "{ACAD_REACTORS"),
        pair(330, "F00"),
        pair(102, "}"),
        pair(330, "F00"),
        pair(100, "vlo_VL"),
    ];
    objects.extend(wanted(&layer));
    let entry = vec![pair(3, "MYDICT"), pair(350, "F00")];
    add(
        &|lines, i| {
            let named = |code: &str| lines[i].trim() == code;
            // The end of the root dictionary's head, the first in the section.
            named("281") && lines[..i].iter().any(|line| line == "OBJECTS")
        },
        entry,
    );
    // Before the end of the section, which is the last ENDSEC.
    let end = (0..lines.len())
        .step_by(2)
        .rfind(|i| lines[*i].trim() == "0" && lines[*i + 1] == "ENDSEC")
        .unwrap();
    let pairs = objects
        .into_iter()
        .flat_map(|(code, v)| [code.to_string(), v]);
    lines.splice(end..end, pairs);
    lines.push(String::new());
    (read_dxf(&lines.join("\r\n")), layer)
}

/// The groups of the object after its class name, numbers written alike.
fn found(document: &CadDocument) -> Groups {
    let text = dxf(document);
    let lines: Vec<&str> = text.lines().collect();
    let start = (0..lines.len())
        .step_by(2)
        .find(|i| lines[*i].trim() == "100" && lines[*i + 1] == "vlo_VL")
        .expect("the object is lost");
    (start + 2..lines.len())
        .step_by(2)
        .take_while(|i| lines[*i].trim() != "0")
        .map(|i| {
            let code: i32 = lines[i].trim().parse().unwrap();
            let value = match code {
                40 => lines[i + 1].trim().parse::<f64>().unwrap().to_string(),
                90..=92 => lines[i + 1].trim().to_string(),
                _ => lines[i + 1].to_string(),
            };
            (code, value)
        })
        .collect()
}

#[test]
fn lisp_data_goes_through_a_dwg_of_every_version() {
    let (document, layer) = drawing();
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        let mut copy = document.clone();
        copy.version = version;
        let mut back = through_dwg(&copy);
        assert_eq!(found(&back), wanted(&layer), "{version:?}");
        // And from that version to another.
        back.version = DxfVersion::AC1018;
        assert_eq!(found(&through_dwg(&back)), wanted(&layer), "{version:?}");
    }
}

#[test]
fn lisp_data_goes_through_a_dxf() {
    let (document, layer) = drawing();
    assert_eq!(found(&document), wanted(&layer));
    assert_eq!(found(&read_dxf(&dxf(&document))), wanted(&layer));
}
