//! A dimension style read from a drawing names its arrowhead blocks, as it
//! names its text style: from R2000 on a file gives the handles alone.

use std::io::Cursor;

use acadrust::tables::{BlockRecord, DimStyle};
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

const STYLE: &str = "Arrows";
const BLOCKS: [&str; 3] = ["_DotSmall", "_None", "_ArchTick"];

fn block(document: &mut CadDocument, name: &str) -> Handle {
    let mut record = BlockRecord::new(name);
    record.handle = document.allocate_handle();
    record.block_entity_handle = document.allocate_handle();
    record.block_end_handle = document.allocate_handle();
    let handle = record.handle;
    document.block_records.add(record).expect("add block");
    handle
}

fn document(version: DxfVersion) -> CadDocument {
    let mut document = CadDocument::with_version(version);
    let [both, first, second] = BLOCKS.map(|name| block(&mut document, name));
    let mut style = DimStyle::new(STYLE);
    style.handle = document.allocate_handle();
    (style.dimblk, style.dimblk1, style.dimblk2) = (both, first, second);
    style.dimsah = true;
    document.dim_styles.add(style).expect("add style");
    document
}

fn names(document: &CadDocument) -> [&str; 3] {
    let style = document.dim_styles.get(STYLE).expect("the style");
    [&style.dimblk_name, &style.dimblk1_name, &style.dimblk2_name].map(String::as_str)
}

#[test]
fn a_dwg_read_names_the_arrowheads() {
    for version in [
        DxfVersion::AC1015,
        DxfVersion::AC1018,
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        let bytes = DwgWriter::write_to_vec(&document(version)).expect("write DWG");
        let read = DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .expect("read DWG");
        assert_eq!(names(&read), BLOCKS, "{version:?}");
    }
}

#[test]
fn a_dxf_read_names_the_arrowheads() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1032] {
        let bytes = DxfWriter::new(&document(version))
            .write_to_vec()
            .expect("write DXF");
        let read = DxfReader::from_reader(Cursor::new(bytes))
            .expect("open DXF")
            .read()
            .expect("read DXF");
        assert_eq!(names(&read), BLOCKS, "{version:?}");
    }
}
