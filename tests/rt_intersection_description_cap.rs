//! The ix_cap2 capture pair (Civil 3D 2018, the application's Properties
//! edit of an intersection on the German tutorial corpus's crossing:
//! Description `"" -> "ECAP update edit"`): the writer's edit writes the
//! record's description slot and carries the class body's bits, the
//! other texts and the references — the application's edited record
//! equals the writer's output byte for byte. Skipped without
//! `IX_CAP2_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::set_intersection_description;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;

const INTERSECTION: u64 = 0x24FF3;

fn intersection_of(doc: &acadrust::CadDocument) -> (Vec<String>, Vec<(u64, u8)>, Vec<u8>) {
    match doc.get_entity(Handle::new(INTERSECTION)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => {
                assert_eq!(a.dxf_name, "AECC_INTERSECTION");
                (a.decode().strings, a.typed_handles(), a.raw_dwg_data.clone().unwrap())
            }
            _ => panic!("the intersection is not a civil record"),
        },
        _ => panic!("the intersection is missing"),
    }
}

#[test]
fn the_description_edit_writes_the_slot_and_carries_the_record() {
    let Some(dir) = std::env::var_os("IX_CAP2_DIR").map(std::path::PathBuf::from) else {
        eprintln!("IX_CAP2_DIR unset: the captured-edit proof is skipped");
        return;
    };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let before = open("ix_cap2_nf2.dwg");
    let after = open("ix_cap2_update2.dwg");

    // The capture's fact: the application's edit wrote exactly the
    // description slot — the texts read the same elsewhere, the
    // references carry, and the record grows by the new text.
    let (before_strings, before_refs, before_raw) = intersection_of(&before);
    let (after_strings, after_refs, after_raw) = intersection_of(&after);
    assert_eq!(before_strings.len(), after_strings.len(), "the text list keeps its length");
    let slots: Vec<usize> = (0..before_strings.len()).filter(|&i| before_strings[i] != after_strings[i]).collect();
    assert_eq!(slots, vec![3], "exactly the description slot differs");
    assert_eq!(before_strings[3], "", "the before description is empty");
    assert_eq!(after_strings[3], "ECAP update edit");
    assert_eq!(before_refs, after_refs, "the references carry");
    assert_eq!(after_raw.len() - before_raw.len(), 33, "the record grows by the new text");

    // The writer's edit on the before record: the record is the
    // application's edited record, byte for byte.
    let mut doc = before;
    set_intersection_description(&mut doc, Handle::new(INTERSECTION), "ECAP update edit").unwrap();
    let (strings, refs, raw) = intersection_of(&doc);
    assert_eq!(strings, after_strings, "the texts read as the application's");
    assert_eq!(refs, after_refs, "the references carry");
    assert_eq!(raw, after_raw, "the record is byte-identical to the application's");

    // Writing the empty description over the application's edited
    // record reads as the captured before-form again (the same writer
    // form applies both ways).
    let mut doc = after;
    set_intersection_description(&mut doc, Handle::new(INTERSECTION), "").unwrap();
    let (strings, _, raw) = intersection_of(&doc);
    assert_eq!(strings, before_strings, "the texts read as the before-form");
    assert_eq!(raw, before_raw, "the record is byte-identical to the before-form");
}

#[test]
fn staged_update_drawing() {
    let (Some(cap), Some(out)) = (
        std::env::var_os("IX_CAP2_DIR").map(std::path::PathBuf::from),
        std::env::var_os("EW_STAGED_DIR").map(std::path::PathBuf::from),
    ) else {
        eprintln!("IX_CAP2_DIR or EW_STAGED_DIR unset: the staged update drawing is skipped");
        return;
    };
    use acadrust::io::dwg::DwgWriter;
    let open = |name: &str| DwgReader::from_file(cap.join(name)).unwrap().read().unwrap();
    let mut doc = open("ix_cap2_nf2.dwg");
    set_intersection_description(&mut doc, Handle::new(INTERSECTION), "ECAP update edit").unwrap();
    let path = out.join("EW19u_crate.dwg");
    DwgWriter::write_to_file(&path, &doc).unwrap();

    // The staged drawing's intersection record is the application's
    // edited record, byte for byte (the file-level end of the same
    // fixed-point the record-level test proves).
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    let after = open("ix_cap2_update2.dwg");
    let (_, _, raw) = intersection_of(&back);
    let (_, _, after_raw) = intersection_of(&after);
    assert_eq!(raw, after_raw, "the staged record is byte-identical to the application's");
    println!("staged {}", path.display());
}

#[test]
fn the_description_edit_refuses_by_name() {
    let Some(dir) = std::env::var_os("IX_CAP2_DIR").map(std::path::PathBuf::from) else {
        eprintln!("IX_CAP2_DIR unset: the refusals are skipped");
        return;
    };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let mut doc = open("ix_cap2_nf2.dwg");

    // A handle that is not an intersection is refused.
    assert!(matches!(
        set_intersection_description(&mut doc, Handle::new(0x24FF5), "ECAP update edit"),
        Err(acadrust::error::DxfError::Parse(_))
    ));
}
