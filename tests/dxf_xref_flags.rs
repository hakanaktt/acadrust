//! Xref state belongs to the BLOCK marker in the BLOCKS section.
use std::io::Cursor;

use acadrust::tables::BlockRecord;
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DxfReader, DxfWriter};

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

#[test]
fn reads_the_unloaded_bit_only_on_xrefs() {
    // Independent of the writer. Accept an older overlay with only bit 8
    // and do not depend on group 70 appearing before group 71.
    let input = concat!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1027\n0\nENDSEC\n",
        "0\nSECTION\n2\nBLOCKS\n",
        "0\nBLOCK\n2\nSite\n70\n4\n71\n1\n1\nsite.dwg\n0\nENDBLK\n",
        "0\nBLOCK\n2\nOld\n71\n3\n70\n8\n1\nold.dwg\n0\nENDBLK\n",
        "0\nBLOCK\n2\nOn\n70\n12\n71\n2\n1\non.dwg\n0\nENDBLK\n",
        "0\nBLOCK\n2\nPlain\n70\n0\n71\n1\n0\nENDBLK\n",
        "0\nBLOCK\n2\nLost\n70\n4\n1\nlost.dwg\n0\nENDBLK\n",
        "0\nENDSEC\n0\nEOF\n"
    );
    let doc = read(input.as_bytes().to_vec());
    let flags = |name| doc.block_records.get(name).unwrap().flags;
    assert!(!flags("Plain").is_xref_unloaded);
    assert!(!flags("Lost").is_xref_unloaded);
    assert!(!flags("On").is_xref_unloaded);
    assert!(flags("Site").is_xref_unloaded);
    assert!(flags("Old").is_xref_overlay);
    assert!(flags("Old").is_xref_unloaded);
}

fn drawing(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    for name in ["Site", "Overlay", "Lost", "Plain"] {
        let mut block = BlockRecord::new(name);
        block.handle = doc.allocate_handle();
        block.block_entity_handle = doc.allocate_handle();
        block.block_end_handle = doc.allocate_handle();
        block.flags.is_xref = matches!(name, "Site" | "Lost");
        // Some callers set only the overlay flag.
        block.flags.is_xref_overlay = name == "Overlay";
        // A leftover unload bit on an ordinary block must not leak into DXF.
        block.flags.is_xref_unloaded = name != "Lost";
        if name != "Plain" {
            block.xref_path = format!("./{name}.dwg");
        }
        doc.block_records.add(block).unwrap();
    }
    doc
}

#[test]
fn writes_unload_and_overlay_flags_on_block_markers() {
    let bytes = DxfWriter::new(&drawing(DxfVersion::AC1032))
        .write_to_vec()
        .unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    let (pairs, remainder) = lines.as_chunks::<2>();
    assert!(remainder.is_empty());
    let flags = |name: &str| {
        pairs
            .split(|p| *p == ["0", "BLOCK"])
            .skip(1)
            .map(|tail| tail.split(|p| p[0] == "0").next().unwrap())
            .find(|row| row.contains(&["2", name]))
            .unwrap()
            .iter()
            .filter(|p| matches!(p[0], "70" | "71"))
            .map(|&[code, value]| (code, value))
            .collect::<Vec<_>>()
    };
    assert_eq!(flags("Plain"), [("70", "0")]);
    assert_eq!(flags("Lost"), [("70", "4")]);
    assert_eq!(flags("Overlay"), [("70", "12"), ("71", "1")]);
    assert_eq!(flags("Site"), [("70", "4"), ("71", "1")]);
}

fn check_round_trip(binary: bool) {
    for version in [DxfVersion::AC1015, DxfVersion::AC1027, DxfVersion::AC1032] {
        let doc = drawing(version);
        let writer = if binary {
            DxfWriter::new_binary(&doc)
        } else {
            DxfWriter::new(&doc)
        };
        let saved = read(writer.write_to_vec().unwrap());
        for name in ["Site", "Overlay", "Lost", "Plain"] {
            let block = saved.block_records.get(name).unwrap();
            let original = doc.block_records.get(name).unwrap();
            assert_eq!(block.xref_path, original.xref_path, "{version:?} {name}");
            assert_eq!(block.flags.is_xref, name != "Plain", "{version:?} {name}");
            assert_eq!(
                block.flags.is_xref_overlay,
                name == "Overlay",
                "{version:?} {name}"
            );
            assert_eq!(
                block.flags.is_xref_unloaded,
                matches!(name, "Site" | "Overlay"),
                "{version:?} {name}"
            );
        }
    }
}

#[test]
fn ascii_dxf_preserves_unloaded_attachments_and_overlays() {
    check_round_trip(false);
}

#[test]
fn binary_dxf_preserves_unloaded_attachments_and_overlays() {
    check_round_trip(true);
}
