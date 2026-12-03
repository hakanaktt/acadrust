//! A multileader's MText word break (context group code 295) survives a DXF round trip in every
//! version. AutoCAD writes 295 from R2000 on (the ACadSharp AC1015–AC1032 DXF samples all have it),
//! and the DXF reader already reads it, but the writer only wrote it for AC1027 and later: older
//! files came back with the default (`true`) instead of the stored `false`.

use std::io::Cursor;

use acadrust::entities::{EntityType, MultiLeader};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

const VERSIONS: [DxfVersion; 6] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

fn drawing(version: DxfVersion, word_break: bool) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    let mut leader = MultiLeader::with_text(
        "Leader",
        Vector3::new(3.0, 3.0, 0.0),
        vec![Vector3::ZERO, Vector3::new(2.0, 2.0, 0.0)],
    );
    leader.context.word_break = word_break;
    doc.add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();
    doc
}

fn dxf_text(doc: &CadDocument) -> String {
    String::from_utf8(DxfWriter::new(doc).write_to_vec().unwrap()).unwrap()
}

fn word_break_after_dxf(doc: &CadDocument) -> bool {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    let word_break = back
        .entities()
        .find_map(|entity| match entity {
            EntityType::MultiLeader(leader) => Some(leader.context.word_break),
            _ => None,
        })
        .expect("the multileader comes back");
    word_break
}

/// Group codes and values of the MULTILEADER entity in an ASCII DXF.
fn multileader_codes(dxf: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = dxf.lines().collect();
    let mut codes = Vec::new();
    let mut inside = false;
    for pair in lines.chunks(2) {
        let [code, value] = pair else { break };
        let Ok(code) = code.trim().parse::<i32>() else {
            continue;
        };
        if code == 0 {
            inside = value.trim() == "MULTILEADER";
        } else if inside {
            codes.push((code, value.trim().to_string()));
        }
    }
    codes
}

#[test]
fn word_break_off_survives_a_dxf_round_trip_in_every_version() {
    for version in VERSIONS {
        assert!(
            !word_break_after_dxf(&drawing(version, false)),
            "word break turned on ({version:?})"
        );
    }
}

#[test]
fn word_break_on_survives_a_dxf_round_trip_in_every_version() {
    for version in VERSIONS {
        assert!(
            word_break_after_dxf(&drawing(version, true)),
            "word break turned off ({version:?})"
        );
    }
}

#[test]
fn the_dxf_writer_writes_group_295_in_every_version() {
    for version in VERSIONS {
        let codes = multileader_codes(&dxf_text(&drawing(version, false)));
        assert!(
            codes
                .iter()
                .any(|(code, value)| *code == 295 && value == "0"),
            "no 295 in the MULTILEADER ({version:?})"
        );
    }
}
