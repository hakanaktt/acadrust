//! A block header's insert list may hold handles of other block records, not
//! just INSERT entities: a link nested inside another link is referenced that
//! way. The DWG writer used to drop every entry that was not an INSERT entity,
//! which left the nested link unreferenced; AutoCAD then purges it together
//! with all of its dependent layers when the file is opened.
//!
//! These tests build small drawings in code and round-trip them through DWG.

use std::io::Cursor;

use acadrust::entities::{EntityType, Insert, Line};
use acadrust::tables::BlockRecord;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};

/// Versions the DWG format stores a block header insert list for: R2000 and
/// newer. AC1015 is the pre-R2007 encoding, the rest are R2007+.
const VERSIONS: [DxfVersion; 5] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

fn add_link(doc: &mut CadDocument, name: &str, unloaded: bool, overlay: bool) -> Handle {
    let mut link = BlockRecord::new(name);
    link.handle = doc.allocate_handle();
    link.block_entity_handle = doc.allocate_handle();
    link.block_end_handle = doc.allocate_handle();
    link.flags.is_xref = true;
    link.flags.is_xref_overlay = overlay;
    link.flags.is_xref_unloaded = unloaded;
    link.xref_path = format!("./{name}.dwg");
    let handle = link.handle;
    doc.block_records.add(link).unwrap();
    handle
}

fn add_plain_block(doc: &mut CadDocument, name: &str) -> Handle {
    let mut block = BlockRecord::new(name);
    block.handle = doc.allocate_handle();
    block.block_entity_handle = doc.allocate_handle();
    block.block_end_handle = doc.allocate_handle();
    let handle = block.handle;
    doc.block_records.add(block).unwrap();
    handle
}

fn add_insert(doc: &mut CadDocument, block_name: &str) -> Handle {
    let insert = Insert::new(block_name, Vector3::ZERO);
    doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap()
}

/// A host link whose insert list references an unloaded attachment, a loaded
/// overlay, and one INSERT entity, plus a normal block with its own INSERT.
fn document_with_nested_links(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);

    let attachment = add_link(&mut doc, "LINK_ATTACH", true, false);
    let overlay = add_link(&mut doc, "LINK_OVERLAY", false, true);

    let mut host = BlockRecord::new("LINK_HOST");
    host.handle = doc.allocate_handle();
    host.block_entity_handle = doc.allocate_handle();
    host.block_end_handle = doc.allocate_handle();
    host.flags.is_xref = true;
    host.xref_path = "./LINK_HOST.dwg".into();
    host.insert_handles = vec![attachment, overlay];
    host.insert_count_bytes = vec![2, 3];
    doc.block_records.add(host).unwrap();

    add_plain_block(&mut doc, "PLAIN_BLOCK");
    add_insert(&mut doc, "PLAIN_BLOCK");

    doc
}

fn dwg_roundtrip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("DWG write failed");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("DWG read failed")
}

fn check_nested_links(version: DxfVersion) {
    let doc = document_with_nested_links(version);
    let attachment = doc.block_records.get("LINK_ATTACH").unwrap().handle;
    let overlay = doc.block_records.get("LINK_OVERLAY").unwrap().handle;
    let plain_insert = doc
        .entities()
        .find_map(|entity| match entity {
            EntityType::Insert(insert) if insert.block_name == "PLAIN_BLOCK" => {
                Some(insert.common.handle)
            }
            _ => None,
        })
        .expect("plain block insert missing before the round-trip");

    let rt = dwg_roundtrip(&doc);

    // The nested links keep their own state through the round-trip.
    let rt_attachment = rt
        .block_records
        .get("LINK_ATTACH")
        .unwrap_or_else(|| panic!("{version:?}: unloaded attachment lost"));
    assert!(
        rt_attachment.flags.is_xref,
        "{version:?}: attachment is no longer a link"
    );
    assert!(
        !rt_attachment.flags.is_xref_overlay,
        "{version:?}: attachment turned into an overlay"
    );
    assert!(
        rt_attachment.flags.is_xref_unloaded,
        "{version:?}: unloaded state lost"
    );
    assert_eq!(rt_attachment.xref_path, "./LINK_ATTACH.dwg");

    let rt_overlay = rt
        .block_records
        .get("LINK_OVERLAY")
        .unwrap_or_else(|| panic!("{version:?}: overlay lost"));
    assert!(
        rt_overlay.flags.is_xref,
        "{version:?}: overlay is no longer a link"
    );
    assert!(
        rt_overlay.flags.is_xref_overlay,
        "{version:?}: overlay flag lost"
    );
    assert!(
        !rt_overlay.flags.is_xref_unloaded,
        "{version:?}: loaded overlay turned unloaded"
    );

    // The host's insert list still names both nested links.
    let rt_host = rt
        .block_records
        .get("LINK_HOST")
        .unwrap_or_else(|| panic!("{version:?}: host link lost"));
    assert_eq!(
        rt_host.insert_handles,
        vec![attachment, overlay],
        "{version:?}: nested link references dropped from the insert list"
    );
    assert_eq!(
        rt_host.insert_count_bytes,
        vec![2, 3],
        "{version:?}: insert count bytes no longer match the insert list"
    );

    // A normal block stays unmarked and keeps its own INSERT.
    let rt_plain = rt
        .block_records
        .get("PLAIN_BLOCK")
        .unwrap_or_else(|| panic!("{version:?}: plain block lost"));
    assert!(
        !rt_plain.flags.is_xref,
        "{version:?}: plain block marked as a link"
    );
    assert!(
        !rt_plain.flags.is_xref_overlay,
        "{version:?}: plain block marked as an overlay"
    );
    assert!(
        !rt_plain.flags.is_xref_unloaded,
        "{version:?}: plain block marked unloaded"
    );
    assert_eq!(
        rt_plain.insert_handles,
        vec![plain_insert],
        "{version:?}: plain block's own INSERT reference lost"
    );
}

#[test]
fn nested_link_references_survive_dwg_roundtrip() {
    for version in VERSIONS {
        check_nested_links(version);
    }
}

/// A link whose insert list is empty must not gain entries, and a plain block
/// with no references must not gain a link mark.
#[test]
fn unreferenced_link_and_plain_block_stay_clean() {
    for version in VERSIONS {
        let mut doc = CadDocument::with_version(version);
        let link = add_link(&mut doc, "LINK_LONE", false, false);
        add_plain_block(&mut doc, "PLAIN_LONE");
        let mut line = Line::from_coords(0.0, 0.0, 0.0, 1.0, 1.0, 0.0);
        line.common.layer = "0".into();
        doc.add_entity(EntityType::Line(line)).unwrap();

        let rt = dwg_roundtrip(&doc);
        let rt_link = rt.block_records.get("LINK_LONE").unwrap();
        assert_eq!(rt_link.handle, link);
        assert!(rt_link.flags.is_xref);
        assert!(rt_link.insert_handles.is_empty());
        let rt_plain = rt.block_records.get("PLAIN_LONE").unwrap();
        assert!(!rt_plain.flags.is_xref);
        assert!(rt_plain.insert_handles.is_empty());
    }
}
