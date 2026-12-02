//! The LTYPE element count (group 73) is a claim about the dashes that
//! follow, not a promise. A negative count must not stop the read: the
//! reader keeps the dashes (group 49) the file holds.

use std::io::Cursor;

use acadrust::DxfReader;

fn dxf(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut text = String::new();
    for (code, value) in pairs {
        text.push_str(code);
        text.push('\n');
        text.push_str(value);
        text.push('\n');
    }
    text.into_bytes()
}

/// A drawing with one LTYPE entry named DASHED that declares `count`
/// elements and holds two dashes.
fn linetype_file(count: &str) -> Vec<u8> {
    dxf(&[
        ("0", "SECTION"),
        ("2", "TABLES"),
        ("0", "TABLE"),
        ("2", "LTYPE"),
        ("70", "1"),
        ("0", "LTYPE"),
        ("5", "2A"),
        ("100", "AcDbSymbolTableRecord"),
        ("100", "AcDbLinetypeTableRecord"),
        ("2", "DASHED"),
        ("70", "0"),
        ("3", "__ __ __"),
        ("72", "65"),
        ("73", count),
        ("40", "0.75"),
        ("49", "0.5"),
        ("74", "0"),
        ("49", "-0.25"),
        ("74", "0"),
        ("0", "ENDTAB"),
        ("0", "ENDSEC"),
        ("0", "EOF"),
    ])
}

fn dash_lengths(count: &str) -> Vec<f64> {
    let document = DxfReader::from_reader(Cursor::new(linetype_file(count)))
        .unwrap()
        .read()
        .unwrap();
    let linetype = document
        .line_types
        .get("DASHED")
        .expect("the linetype is read");
    linetype
        .elements
        .iter()
        .map(|element| element.length)
        .collect()
}

#[test]
fn a_negative_element_count_keeps_the_dashes_present() {
    assert_eq!(dash_lengths("-1"), vec![0.5, -0.25]);
}

#[test]
fn the_most_negative_element_count_keeps_the_dashes_present() {
    assert_eq!(dash_lengths("-32768"), vec![0.5, -0.25]);
}

#[test]
fn a_matching_element_count_keeps_the_dashes_present() {
    assert_eq!(dash_lengths("2"), vec![0.5, -0.25]);
}
