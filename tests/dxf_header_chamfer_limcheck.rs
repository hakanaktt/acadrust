//! $CHAMFERC, $CHAMFERD and $LIMCHECK are read by the DXF reader, so the DXF
//! writer must write them.
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter};
use std::io::Cursor;

#[test]
fn dxf_header_keeps_chamfer_length_angle_and_limcheck() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let h = &mut doc.header;
    (h.chamfer_length, h.chamfer_angle) = (2.5, 30.0);
    h.limit_check = true;
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let rt = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    let h = &rt.header;
    assert_eq!((h.chamfer_length, h.chamfer_angle), (2.5, 30.0));
    assert!(h.limit_check);
}
