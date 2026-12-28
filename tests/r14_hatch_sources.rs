use acadrust::{
    entities::{Circle, Insert},
    tables::BlockRecord,
    xdata::{ExtendedDataRecord, XDataValue},
    CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType, Handle, Vector3,
};
use std::io::Cursor;

fn source(valid: bool, null: bool) -> (CadDocument, Handle, Handle) {
    use XDataValue::{Integer16 as s, Integer32 as n, Point3D as p, Real as r};
    let mut d = CadDocument::with_version(DxfVersion::AC1018);
    let mut block = BlockRecord::new("*X1");
    block.handle = d.allocate_handle();
    d.block_records.add(block).unwrap();
    let boundary = d.add_entity(EntityType::Circle(Circle::new())).unwrap();
    let mut ins = Insert::new("*X1", Vector3::ZERO);
    let mut record = ExtendedDataRecord::new("ACAD");
    let link = if null {
        XDataValue::Handle(Handle::NULL)
    } else if valid {
        XDataValue::Handle(boundary)
    } else {
        s(1)
    };
    record.values = vec![
        XDataValue::String("R14_HATCH_DATA".into()),
        p(Vector3::UNIT_X),
        p(Vector3::UNIT_Y),
        p(Vector3::UNIT_Z),
        r(0.),
        p(Vector3::UNIT_Z),
        XDataValue::String("SOLID".into()),
        s(1),
        s(1),
        n(1),
        n(1),
        n(1),
        s(2),
        r(0.),
        r(0.),
        r(1.),
        r(0.),
        r(std::f64::consts::TAU),
        s(1),
        n(1),
        link,
        s(0),
        s(1),
        n(0),
    ];
    ins.common.extras_mut().extended_data.upsert_record(record);
    let h = d.add_entity(EntityType::Insert(Box::new(ins))).unwrap();
    (cycle(&d), h, boundary)
}
fn cycle(d: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(d).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}
#[test]
fn preserve_loop_source_on_conversion_and_rewrite() {
    let (d, h, b) = source(true, false);
    for doc in [&d, &cycle(&d)] {
        let Some(EntityType::Hatch(hatch)) = doc.get_entity(h) else {
            panic!("expected hatch")
        };
        assert!(hatch.is_associative);
        assert_eq!(hatch.paths[0].boundary_handles, [b]);
    }
}
#[test]
fn leave_an_unrecognised_reference_on_the_insert() {
    let (d, h, _) = source(false, false);
    assert!(matches!(d.get_entity(h), Some(EntityType::Insert(_))));
}
#[test]
fn explicit_null_source_is_not_a_live_association() {
    let (d, h, _) = source(true, true);
    let Some(EntityType::Hatch(hatch)) = d.get_entity(h) else {
        panic!("expected hatch")
    };
    assert!(!hatch.is_associative);
    assert!(hatch.paths[0].boundary_handles.is_empty());
}
