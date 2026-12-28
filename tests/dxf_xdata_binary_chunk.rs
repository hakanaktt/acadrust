//! An XDATA binary chunk (group 1004) is read as hex digit pairs.

use std::io::Cursor;

use acadrust::entities::EntityType;
use acadrust::xdata::XDataValue;
use acadrust::DxfReader;

fn read_chunk(hex: &str) -> Vec<XDataValue> {
    let dxf = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nAPPID\n70\n1\n0\nAPPID\n2\nACME\n70\n0\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n1.0\n21\n1.0\n31\n0.0\n1001\nACME\n1004\n{hex}\n0\nENDSEC\n0\nEOF\n"
    );
    let document = DxfReader::from_reader(Cursor::new(dxf.into_bytes()))
        .unwrap()
        .read()
        .unwrap();
    let Some(EntityType::Line(line)) = document.entities().next() else {
        panic!("expected EntityType::Line");
    };
    line.common.extended_data().get_record("ACME").expect("ACME XDATA").values.clone()
}

#[test]
fn hex_pairs_become_bytes() {
    assert_eq!(read_chunk("0AFF"), [XDataValue::BinaryData(vec![0x0A, 0xFF])]);
}

#[test]
fn a_pair_cut_inside_a_character_is_skipped() {
    // `é` takes bytes 3 and 4: the pair at bytes 2..4 would cut it.
    assert_eq!(read_chunk("0Axé"), [XDataValue::BinaryData(vec![0x0A])]);
}
