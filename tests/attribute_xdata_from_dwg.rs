//! XDATA on the attributes of a block reference is decoded when a DWG is read,
//! as it is on every other entity. An `Insert` holds its attributes itself, so
//! they are not among the document's entities.

use std::io::Cursor;

use acadrust::entities::EntityType;
use acadrust::types::DxfVersion;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, DwgReadOptions, DwgReader, DwgWriter, DxfReader, DxfWriter};

const HEAD: &str = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nAPPID\n70\n2\n0\nAPPID\n2\nACME\n70\n0\n0\nAPPID\n2\nOTHER\n70\n0\n0\nENDTAB\n0\nENDSEC\n";
const DOOR: &str = "0\nBLOCK\n8\n0\n2\nDOOR\n70\n2\n10\n0.0\n20\n0.0\n30\n0.0\n3\nDOOR\n1\n\n0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n1.0\n21\n1.0\n31\n0.0\n0\nENDBLK\n8\n0\n";
/// A reference to DOOR: one attribute has the data of two applications, one has none.
const REFERENCE: &str = "0\nINSERT\n8\n0\n66\n1\n2\nDOOR\n10\n5.0\n20\n5.0\n30\n0.0\n0\nATTRIB\n8\n0\n10\n5.0\n20\n5.0\n30\n0.0\n40\n2.5\n1\n101\n2\nROOM\n70\n0\n1001\nACME\n1000\npin 3\n1003\n0\n1070\n7\n1001\nOTHER\n1040\n2.5\n0\nATTRIB\n8\n0\n10\n5.0\n20\n9.0\n30\n0.0\n40\n2.5\n1\nleft\n2\nSIDE\n70\n0\n0\nSEQEND\n8\n0\n";

/// The reference in model space, and one inside a block.
fn source(version: DxfVersion) -> CadDocument {
    let host = "0\nBLOCK\n8\n0\n2\nHOST\n70\n0\n10\n0.0\n20\n0.0\n30\n0.0\n3\nHOST\n1\n\n";
    let dxf = format!(
        "{HEAD}0\nSECTION\n2\nBLOCKS\n{DOOR}{host}{REFERENCE}0\nENDBLK\n8\n0\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{REFERENCE}0\nENDSEC\n0\nEOF\n"
    );
    let mut document = DxfReader::from_reader(Cursor::new(dxf)).unwrap().read().unwrap();
    document.version = version;
    document
}

fn read(dwg: Vec<u8>, options: DwgReadOptions) -> CadDocument {
    DwgReader::from_stream_with_options(Cursor::new(dwg), options).read().unwrap()
}

/// The XDATA of each attribute of each reference, by tag.
fn attribute_xdata(document: &CadDocument) -> Vec<(String, Vec<ExtendedDataRecord>)> {
    document
        .entities()
        .filter_map(|entity| match entity {
            EntityType::Insert(insert) => Some(&insert.attributes),
            _ => None,
        })
        .flatten()
        .map(|a| (a.tag.clone(), a.common.extended_data().records().to_vec()))
        .collect()
}

/// How many applications' data each attribute has as the DWG holds it.
fn raw_blocks(document: &CadDocument) -> Vec<usize> {
    document
        .entities()
        .filter_map(|entity| match entity {
            EntityType::Insert(insert) => Some(&insert.attributes),
            _ => None,
        })
        .flatten()
        .map(|a| a.common.extended_data().raw_dwg_eed.len())
        .collect()
}

fn expected() -> Vec<(String, Vec<ExtendedDataRecord>)> {
    let mut acme = ExtendedDataRecord::new("ACME");
    acme.values = vec![
        XDataValue::String("pin 3".into()),
        XDataValue::LayerName("0".into()),
        XDataValue::Integer16(7),
    ];
    let mut other = ExtendedDataRecord::new("OTHER");
    other.values = vec![XDataValue::Real(2.5)];
    let reference = [("ROOM".to_string(), vec![acme, other]), ("SIDE".to_string(), Vec::new())];
    reference.iter().chain(&reference).cloned().collect()
}

// Narrow (code page) strings before R2007, UTF-16 from R2007 on.
const VERSIONS: [DxfVersion; 5] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

#[test]
fn attribute_xdata_survives_dwg_and_the_dxf_made_from_it() {
    for version in VERSIONS {
        let source = source(version);
        assert_eq!(attribute_xdata(&source), expected(), "{version:?}: DXF input");
        let dwg = DwgWriter::write_to_vec(&source).unwrap();
        let opened = read(dwg, DwgReadOptions::default());
        assert_eq!(attribute_xdata(&opened), expected(), "{version:?}: DWG");
        let dxf = DxfWriter::new(&opened).write_to_vec().unwrap();
        let back = DxfReader::from_reader(Cursor::new(dxf)).unwrap().read().unwrap();
        assert_eq!(attribute_xdata(&back), expected(), "{version:?}: DWG to DXF");
        // A save writes what is kept both raw and decoded once.
        let resaved = read(DwgWriter::write_to_vec(&opened).unwrap(), DwgReadOptions::default());
        assert_eq!(attribute_xdata(&resaved), expected(), "{version:?}: saved again");
        assert_eq!(raw_blocks(&opened), [2, 0, 2, 0], "{version:?}");
        assert_eq!(raw_blocks(&resaved), [2, 0, 2, 0], "{version:?}: saved again");
    }
}

#[test]
fn a_read_without_roundtrip_data_keeps_attribute_xdata_only_decoded() {
    for version in VERSIONS {
        let dwg = DwgWriter::write_to_vec(&source(version)).unwrap();
        let lean = read(dwg, DwgReadOptions::default().without_roundtrip_data());
        assert_eq!(attribute_xdata(&lean), expected(), "{version:?}");
        for entity in lean.entities() {
            let EntityType::Insert(insert) = entity else { continue };
            assert!(
                insert.attributes.iter().all(|a| a.common.extended_data().raw_dwg_eed.is_empty()),
                "{version:?}"
            );
        }
        // A save re-encodes it.
        let resaved = read(DwgWriter::write_to_vec(&lean).unwrap(), DwgReadOptions::default());
        assert_eq!(attribute_xdata(&resaved), expected(), "{version:?}: saved again");
    }
}
