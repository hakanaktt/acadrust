//! A DICTIONARY has a duplicate-record cloning flag (DXF 281) only from
//! R2000: an R13/R14 DWG record has no field for it and an R13/R14 DXF has no
//! group for it. Reading such a record must give the flag its default, the
//! value `Dictionary::new()` gives (1, keep existing), so the dictionary reads
//! back as it was written and a later save does not turn it into 0. An
//! R13/R14 DXF must not carry the group.

use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, DxfWriter};
use std::io::Cursor;

fn with_version(doc: &CadDocument, version: DxfVersion) -> CadDocument {
    let mut copy = doc.clone();
    copy.version = version;
    copy
}

fn dwg_roundtrip(doc: &CadDocument, version: DxfVersion) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(&with_version(doc, version)).expect("write dwg");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("parse dwg")
}

/// Each dictionary's cloning flag.
fn cloning_flags(doc: &CadDocument) -> Vec<i16> {
    doc.objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Dictionary(d) => Some(d.duplicate_cloning),
            _ => None,
        })
        .collect()
}

/// The group pairs of a DXF text file, codes and values trimmed.
fn pairs(dxf: &[u8]) -> Vec<(i32, String)> {
    let text = String::from_utf8_lossy(dxf);
    let lines: Vec<&str> = text.lines().collect();
    lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            (
                pair[0].trim().parse().expect("group code"),
                pair[1].trim().to_string(),
            )
        })
        .collect()
}

/// The groups of every record named `name` (after its `0`, up to the next `0`).
fn records(pairs: &[(i32, String)], name: &str) -> Vec<Vec<(i32, String)>> {
    let mut found = Vec::new();
    for (index, (code, value)) in pairs.iter().enumerate() {
        if *code == 0 && value == name {
            found.push(
                pairs[index + 1..]
                    .iter()
                    .take_while(|(code, _)| *code != 0)
                    .cloned()
                    .collect(),
            );
        }
    }
    found
}

#[test]
fn r13_and_r14_dwg_dictionaries_read_back_with_the_default_cloning_flag() {
    let doc = CadDocument::new();
    let written = cloning_flags(&doc);
    assert!(!written.is_empty(), "a new document has dictionaries");
    assert!(written.iter().all(|flag| *flag == 1), "{written:?}");
    for version in [DxfVersion::AC1012, DxfVersion::AC1014] {
        let read = cloning_flags(&dwg_roundtrip(&doc, version));
        assert!(!read.is_empty(), "{version:?}");
        assert!(read.iter().all(|flag| *flag == 1), "{version:?}: {read:?}");
    }
}

#[test]
fn an_r14_drawing_saved_as_r2000_keeps_the_default_cloning_flag() {
    let read = dwg_roundtrip(&CadDocument::new(), DxfVersion::AC1014);
    let again = dwg_roundtrip(&read, DxfVersion::AC1015);
    let flags = cloning_flags(&again);
    assert!(flags.iter().all(|flag| *flag == 1), "{flags:?}");
}

#[test]
fn an_r14_dxf_dictionary_has_no_cloning_flag() {
    let doc = with_version(&CadDocument::new(), DxfVersion::AC1014);
    let dxf = DxfWriter::new(&doc).write_to_vec().expect("write dxf");
    let pairs = pairs(&dxf);
    let dictionaries = records(&pairs, "DICTIONARY");
    assert!(!dictionaries.is_empty());
    for record in dictionaries
        .iter()
        .chain(records(&pairs, "ACDBDICTIONARYWDFLT").iter())
    {
        assert!(
            !record.iter().any(|(code, _)| *code == 281),
            "R14 dictionary with 281: {record:?}"
        );
    }
}

#[test]
fn an_r2000_dxf_dictionary_keeps_its_cloning_flag() {
    // Control: from R2000 the group is written.
    let doc = with_version(&CadDocument::new(), DxfVersion::AC1015);
    let dxf = DxfWriter::new(&doc).write_to_vec().expect("write dxf");
    let pairs = pairs(&dxf);
    let dictionaries = records(&pairs, "DICTIONARY");
    assert!(!dictionaries.is_empty());
    for record in &dictionaries {
        assert!(
            record.iter().any(|(code, _)| *code == 281),
            "R2000 dictionary without 281: {record:?}"
        );
    }
}
