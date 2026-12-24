use acadrust::{
    entities::Line, types::LineWeight, CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType,
};
use std::io::Cursor;

fn check(version: DxfVersion, weight: LineWeight) {
    let mut d = CadDocument::with_version(version);
    let mut line = Line::from_coords(0., 0., 0., 100., 0., 0.);
    line.common.line_weight = weight;
    let h = d.add_entity(EntityType::Line(line)).unwrap();
    let bytes = DwgWriter::write_to_vec(&d).unwrap();
    let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(read.get_entity(h).unwrap().common().line_weight, weight);
}
#[test]
fn r14_missing_weight_inherits() {
    check(DxfVersion::AC1014, LineWeight::ByLayer);
}
#[test]
fn r13_missing_weight_inherits() {
    check(DxfVersion::AC1012, LineWeight::ByLayer);
}
#[test]
fn r2000_zero_is_explicit() {
    check(DxfVersion::AC1015, LineWeight::Value(0));
}
