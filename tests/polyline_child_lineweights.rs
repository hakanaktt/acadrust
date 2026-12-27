use acadrust::{DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

#[test]
fn heavy_polyline_retains_independent_child_lineweights() {
    let input = concat!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n0\nENDSEC\n",
        "0\nSECTION\n2\nENTITIES\n",
        "0\nPOLYLINE\n5\n20\n8\n0\n370\n35\n66\n1\n70\n4\n",
        "0\nVERTEX\n5\n21\n8\n0\n370\n9\n10\n0\n20\n0\n70\n16\n",
        "0\nVERTEX\n5\n22\n8\n0\n370\n25\n10\n1\n20\n1\n70\n16\n",
        "0\nVERTEX\n5\n23\n8\n0\n10\n2\n20\n0\n70\n16\n",
        "0\nSEQEND\n5\n24\n8\n0\n370\n50\n0\nENDSEC\n0\nEOF\n"
    );
    let doc = DxfReader::from_reader(Cursor::new(input.as_bytes()))
        .unwrap()
        .read()
        .unwrap();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let saved = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let out = String::from_utf8(DxfWriter::new(&saved).write_to_vec().unwrap()).unwrap();
    let lines: Vec<_> = out.lines().map(str::trim).collect();
    let mut records = Vec::new();
    let mut child = false;
    for pair in lines.as_chunks::<2>().0 {
        if pair[0] == "0" {
            child = matches!(pair[1], "VERTEX" | "SEQEND");
            if child {
                records.push((pair[1], "-1"));
            }
        } else if child && pair[0] == "370" {
            records.last_mut().unwrap().1 = pair[1];
        }
    }
    assert_eq!(
        records,
        [
            ("VERTEX", "9"),
            ("VERTEX", "25"),
            ("VERTEX", "-1"),
            ("SEQEND", "50")
        ]
    );
}
