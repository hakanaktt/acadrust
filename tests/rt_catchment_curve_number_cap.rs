#![cfg(feature = "civil")]
//! The catu capture pair (Civil 3D 2027, the application's CurveNumber
//! edit of a catchment, `40 -> 80`): the writer's edit writes the
//! record's curve-number bit-short and carries the rest of the class
//! body's bits, the texts and the references — the application's
//! edited record equals the writer's output byte for byte. Skipped
//! without `CATU_CAP_DIR`.
use acadrust::classes::civil::set_catchment_curve_number;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;

const CATCHMENT: u64 = 0x202F;

fn catchment_of(doc: &acadrust::CadDocument) -> (Vec<String>, Vec<(u64, u8)>, Vec<u8>) {
    match doc.get_entity(Handle::new(CATCHMENT)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => {
                assert_eq!(a.dxf_name, "AECC_CATCHMENT");
                (a.decode().strings, a.typed_handles(), a.raw_dwg_data.clone().unwrap())
            }
            _ => panic!("the catchment is not a civil record"),
        },
        _ => panic!("the catchment is missing"),
    }
}

#[test]
fn the_curve_number_edit_writes_the_field_and_carries_the_record() {
    let Some(dir) = std::env::var_os("CATU_CAP_DIR").map(std::path::PathBuf::from) else {
        eprintln!("CATU_CAP_DIR unset: the captured-edit proof is skipped");
        return;
    };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let before = open("catu_cap_nf2.dwg");
    let after = open("catu_cap_update.dwg");

    // The capture's fact: the application's edit changed exactly the
    // field's payload — the record kept its length, and everything
    // outside the field's two-byte window (record bytes 2720..2722)
    // is byte-identical between the two stages.
    let (before_strings, before_refs, before_raw) = catchment_of(&before);
    let (after_strings, after_refs, after_raw) = catchment_of(&after);
    assert_eq!(before_strings, after_strings, "the texts carry");
    assert_eq!(before_refs, after_refs, "the references carry");
    assert_eq!(before_raw.len(), after_raw.len(), "the record keeps its length");
    let field = 2720..2722;
    let outside = (0..before_raw.len())
        .filter(|&i| !field.contains(&i) && before_raw[i] != after_raw[i])
        .count();
    assert_eq!(outside, 0, "the stages differ exactly in the field");

    // The writer's edit on the before record: the record is the
    // application's edited record, byte for byte.
    let mut doc = before;
    set_catchment_curve_number(&mut doc, Handle::new(CATCHMENT), 80).unwrap();
    let (strings, refs, raw) = catchment_of(&doc);
    assert_eq!(strings, after_strings, "the texts carry");
    assert_eq!(refs, after_refs, "the references carry");
    assert_eq!(raw, after_raw, "the record is byte-identical to the application's");
}

#[test]
fn staged_update_drawing() {
    let (Some(cap), Some(out)) = (
        std::env::var_os("CATU_CAP_DIR").map(std::path::PathBuf::from),
        std::env::var_os("EW_STAGED_DIR").map(std::path::PathBuf::from),
    ) else {
        eprintln!("CATU_CAP_DIR or EW_STAGED_DIR unset: the staged update drawing is skipped");
        return;
    };
    use acadrust::io::dwg::DwgWriter;
    let mut doc = DwgReader::from_file(cap.join("catu_cap_nf2.dwg")).unwrap().read().unwrap();
    set_catchment_curve_number(&mut doc, Handle::new(CATCHMENT), 80).unwrap();
    let path = out.join("EW23u_crate.dwg");
    DwgWriter::write_to_file(&path, &doc).unwrap();

    // The staged drawing's catchment record is the application's
    // edited record, byte for byte (the file-level end of the same
    // fixed-point the record-level test proves).
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    let after = DwgReader::from_file(cap.join("catu_cap_update.dwg")).unwrap().read().unwrap();
    let (_, _, raw) = catchment_of(&back);
    let (_, _, after_raw) = catchment_of(&after);
    assert_eq!(raw, after_raw, "the staged record is byte-identical to the application's");
    println!("staged {}", path.display());
}

#[test]
fn the_curve_number_edit_refuses_by_name() {
    let Some(dir) = std::env::var_os("CATU_CAP_DIR").map(std::path::PathBuf::from) else {
        eprintln!("CATU_CAP_DIR unset: the refusals are skipped");
        return;
    };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let mut doc = open("catu_cap_nf2.dwg");

    // A zero curve number is refused: the capture does not pin the
    // application's form of a zero.
    assert!(matches!(
        set_catchment_curve_number(&mut doc, Handle::new(CATCHMENT), 0),
        Err(acadrust::error::DxfError::Parse(_))
    ));
    // A handle that is not a catchment is refused.
    assert!(matches!(
        set_catchment_curve_number(&mut doc, Handle::new(0x2032), 80),
        Err(acadrust::error::DxfError::Parse(_))
    ));
}
