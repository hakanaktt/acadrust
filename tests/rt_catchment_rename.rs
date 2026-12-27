//! The bandcatchedit capture pair (Civil 3D 2027, the user's rename of
//! a catchment): the writer's rename writes the record's name slot and
//! carries the class body's bits (the record's own per-save counter
//! bytes carried), the other texts and the references — the
//! application's renamed record differs from the writer's output only
//! in its per-save counter bytes. Skipped without
//! `BANDCATCHEDIT_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::set_catchment_name;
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

/// The application's per-save counter bytes of the catchment's class
/// body: three bytes the record re-stamps on every save (the same run
/// moves in every saved pair of this capture), churn the writer does
/// not claim — its own value is carried.
const COUNTER_WINDOW: std::ops::Range<usize> = 350..358;

#[test]
fn the_rename_writes_the_name_slot_and_carries_the_record() {
    let Some(dir) = std::env::var_os("BANDCATCHEDIT_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let before = open("L5_catchment_labels_done.dwg");
    let after = open("L5_catchment_labels_done_1.dwg");

    // The capture's fact: the application's rename wrote the name slot
    // and left the record's other texts and references alone.
    let (before_strings, _before_refs, _) = catchment_of(&before);
    let (after_strings, after_refs, after_raw) = catchment_of(&after);
    assert_eq!(before_strings[2], "Catchment - (1)");
    assert_eq!(after_strings[2], "Catchment - Bla");
    assert_eq!(before_strings.len(), after_strings.len());

    // The writer's rename on the before record: the texts read as the
    // application's renamed record, the references carry, and the raw
    // record equals the application's outside the counter window.
    let mut doc = before;
    set_catchment_name(&mut doc, Handle::new(CATCHMENT), "Catchment - Bla").unwrap();
    let (strings, refs, raw) = catchment_of(&doc);
    assert_eq!(strings, after_strings, "the texts read as the application's");
    assert_eq!(refs, after_refs, "the references carry");
    assert_eq!(raw.len(), after_raw.len(), "the record keeps its length");
    let outside = (0..raw.len().min(after_raw.len()))
        .filter(|&i| raw[i] != after_raw[i] && !COUNTER_WINDOW.contains(&i))
        .count();
    assert_eq!(outside, 0, "the class body carries outside the counter window");

    // A second rename, over the application's renamed record, reads as
    // the application's next stage (the same writer form applies).
    let mut doc = open("L5_catchment_labels_done_1.dwg");
    set_catchment_name(&mut doc, Handle::new(CATCHMENT), "Catchment - Foo").unwrap();
    let (strings, _, _) = catchment_of(&doc);
    assert_eq!(strings[2], "Catchment - Foo");
}

#[test]
fn the_rename_refuses_by_name() {
    let Some(dir) = std::env::var_os("BANDCATCHEDIT_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let mut doc = open("L5_catchment_labels_done.dwg");

    // An empty name is refused.
    assert!(matches!(
        set_catchment_name(&mut doc, Handle::new(CATCHMENT), "   "),
        Err(acadrust::error::DxfError::Parse(_))
    ));
    // A handle that is not a catchment is refused.
    assert!(matches!(
        set_catchment_name(&mut doc, Handle::new(0x2032), "Catchment - Bla"),
        Err(acadrust::error::DxfError::Parse(_))
    ));
}
