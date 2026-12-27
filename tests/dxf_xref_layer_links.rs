//! DXF names a dependent table entry after the reference's block in the host.
use acadrust::tables::{BlockRecord, Layer, LineType, TextStyle};
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter, Handle};
use std::io::Cursor;

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn check_links(doc: &CadDocument, alias: &str, expected: Handle) {
    let layer = doc.layers.get(&format!("{alias}|ROAD")).unwrap();
    let line = doc.line_types.get(&format!("{alias}|DASH")).unwrap();
    let style = doc.text_styles.get(&format!("{alias}|LABEL")).unwrap();
    assert_eq!(layer.xref_block_record_handle, expected, "{}", layer.name);
    assert_eq!(line.xref_block_record_handle, expected, "{}", line.name);
    assert_eq!(style.xref_block_record_handle, expected, "{}", style.name);
}

fn check_aliases(binary: bool) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    for alias in ["Plan", "Survey"] {
        let mut block = BlockRecord::new(alias);
        block.handle = doc.allocate_handle();
        block.block_entity_handle = doc.allocate_handle();
        block.block_end_handle = doc.allocate_handle();
        block.flags.is_xref = true;
        block.flags.is_xref_overlay = alias == "Survey";
        block.xref_path = format!("./source-{alias}.dwg");
        let handle = block.handle;
        doc.block_records.add(block).unwrap();
        doc.add_xref_linetype(alias, &LineType::new("DASH"))
            .unwrap();
        doc.add_xref_layer(alias, "ROAD", &Layer::new("source"))
            .unwrap();
        let mut style = TextStyle::new(format!("{alias}|LABEL"));
        style.handle = doc.allocate_handle();
        style.xref_dependent = true;
        style.xref_block_record_handle = handle;
        doc.text_styles.add(style).unwrap();
        check_links(&doc, alias, handle);
    }
    let writer = if binary {
        DxfWriter::new_binary(&doc)
    } else {
        DxfWriter::new(&doc)
    };
    let loaded = read(writer.write_to_vec().unwrap());
    for alias in ["Plan", "Survey"] {
        let handle = loaded.block_records.get(alias).unwrap().handle;
        assert!(!handle.is_null());
        check_links(&loaded, alias, handle);
    }
}

#[test]
fn ascii_resolves_aliased_attachment_and_overlay() {
    check_aliases(false);
}

#[test]
fn binary_resolves_aliased_attachment_and_overlay() {
    check_aliases(true);
}

// An input independent of acadrust's writer. Group 330 gives the table
// owner. Only BLOCK names the external file and records the overlay flag.
fn host(prefix: &str, flags: i16, block: &str, block_flags: i16) -> CadDocument {
    let dxf = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1027\n0\nENDSEC\n\
         0\nSECTION\n2\nTABLES\n\
         0\nTABLE\n2\nLTYPE\n5\n10\n70\n1\n\
         0\nLTYPE\n5\n1001\n330\n10\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n\
         2\n{prefix}|DASH\n70\n{flags}\n3\nDash\n72\n65\n73\n0\n40\n0\n0\nENDTAB\n\
         0\nTABLE\n2\nLAYER\n5\n11\n70\n1\n\
         0\nLAYER\n5\n1002\n330\n11\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n\
         2\n{prefix}|ROAD\n70\n{flags}\n62\n7\n6\nCONTINUOUS\n0\nENDTAB\n\
         0\nTABLE\n2\nSTYLE\n5\n12\n70\n1\n\
         0\nSTYLE\n5\n1003\n330\n12\n100\nAcDbSymbolTableRecord\n100\nAcDbTextStyleTableRecord\n\
         2\n{prefix}|LABEL\n70\n{flags}\n40\n0\n41\n1\n3\ntxt.shx\n0\nENDTAB\n\
         0\nTABLE\n2\nBLOCK_RECORD\n5\n1\n70\n1\n\
         0\nBLOCK_RECORD\n5\n2000\n330\n1\n100\nAcDbSymbolTableRecord\n\
         100\nAcDbBlockTableRecord\n2\n{block}\n0\nENDTAB\n0\nENDSEC\n\
         0\nSECTION\n2\nBLOCKS\n\
         0\nBLOCK\n5\n2001\n330\n2000\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockBegin\n\
         2\n{block}\n70\n{block_flags}\n10\n0\n20\n0\n30\n0\n3\n{block}\n1\n./source.dwg\n\
         0\nENDBLK\n5\n2002\n330\n2000\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockEnd\n\
         0\nENDSEC\n0\nEOF\n"
    );
    read(dxf.into_bytes())
}

#[test]
fn a_nested_overlay_uses_the_full_block_name() {
    let doc = host("PLAN|Site", 16, "Plan|Site", 8);
    check_links(&doc, "PLAN|Site", Handle::new(0x2000));
}

#[test]
fn only_dependent_entries_with_a_matching_reference_get_a_link() {
    for (prefix, flags, block_flags) in [
        ("Plan", 0, 4),       // Local entry with a qualified name
        ("Plan", 16, 0),      // Ordinary block
        ("source", 16, 4),    // File stem instead of the alias
        ("Plan|Site", 16, 4), // Only the root exists
        ("", 16, 4),          // Missing prefix
    ] {
        let doc = host(prefix, flags, "Plan", block_flags);
        check_links(&doc, prefix, Handle::NULL);
    }
}
