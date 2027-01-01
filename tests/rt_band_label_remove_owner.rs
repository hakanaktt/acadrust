//! The bandcatchedit L4b capture pair (Civil 3D 2027, the user's save of
//! a deleted pipe network band label group): the remover's applied
//! deletion leaves the owner profile view's class-body reference to the
//! group zeroed, kind kept, with the record's body bits otherwise equal —
//! the application's repair. Skipped without `BANDCATCHEDIT_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::ToolsetEntity;
use acadrust::classes::aec::civil::remove_band_section_label_group;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;

const GROUP: u64 = 0x4964;
const OWNER: u64 = 0x3659;

fn arch(doc: &acadrust::CadDocument, handle: u64) -> ToolsetEntity {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.clone(),
            _ => panic!("the handle is not an arch entity"),
        },
        _ => panic!("the handle is not in the drawing"),
    }
}

fn has_namer(doc: &acadrust::CadDocument, handle: u64) -> bool {
    doc.entities().any(|e| match e {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) => {
                x.common.handle.value() != handle && a.typed_handles().iter().any(|(h, _)| *h == handle)
            }
            _ => false,
        },
        _ => false,
    })
}

#[test]
fn the_applied_delete_repairs_the_owner_reference() {
    let Some(dir) = std::env::var_os("BANDCATCHEDIT_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let before = open("L4_viewframe_labels_done_1.dwg");
    let after = open("L4b_pipeband_2.dwg");

    // The application's form: the group gone, the owner profile view's
    // soft pointer to it zeroed, kind kept, the rest of the record equal.
    assert!(before.get_entity(Handle::new(GROUP)).is_some());
    assert!(after.get_entity(Handle::new(GROUP)).is_none());
    let owner_before = arch(&before, OWNER);
    let owner_after = arch(&after, OWNER);
    assert_eq!(owner_before.dxf_name, "AECC_PROFILE_VIEW");
    let refs_before = owner_before.typed_handles();
    let refs_after = owner_after.typed_handles();
    assert_eq!(refs_before.len(), refs_after.len());
    let mut changed = Vec::new();
    for (i, (b, a)) in refs_before.iter().zip(refs_after.iter()).enumerate() {
        if b != a {
            assert_eq!((a.0, a.1), (0, b.1), "the slot is zeroed, kind kept (slot {i})");
            assert_eq!((b.0, b.1), (GROUP, 5), "the slot named the group (slot {i})");
            changed.push(i);
        }
    }
    assert_eq!(changed, vec![1], "exactly the owner's slot 1 changed");
    assert!(!has_namer(&after, GROUP), "nothing names the removed group in the application's drawing");
    let raw_before = owner_before.raw_dwg_data.as_deref().unwrap();
    let raw_after = owner_after.raw_dwg_data.as_deref().unwrap();
    assert_eq!(raw_before.len() - raw_after.len(), 2, "the record is two bytes shorter");
    for i in 0..raw_after.len() * 8 - 16 * 8 {
        // the changed reference is at the record's tail; the body is equal
        if i / 8 < 1780 {
            assert_eq!(
                (raw_before[i / 8] >> (7 - i % 8)) & 1,
                (raw_after[i / 8] >> (7 - i % 8)) & 1,
                "body bit {i}"
            );
        }
    }

    // The remover reproduces the form.
    let mut doc = open("L4_viewframe_labels_done_1.dwg");
    remove_band_section_label_group(&mut doc, Handle::new(GROUP)).unwrap();
    let path = std::env::temp_dir().join(format!("rt_band_remove_owner_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &doc).unwrap();
    let written = DwgReader::from_file(&path).unwrap().read().unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(written.get_entity(Handle::new(GROUP)).is_none(), "the group is gone");
    assert!(!has_namer(&written, GROUP), "nothing names the removed group");
    let owner_written = arch(&written, OWNER);
    assert_eq!(owner_written.typed_handles(), refs_after, "the owner's references are the application's");
    let raw_written = owner_written.raw_dwg_data.as_deref().unwrap();
    assert_eq!(raw_written.len(), raw_after.len(), "the owner's record length is the application's");
    assert_eq!(&raw_written[..raw_written.len() - 1], &raw_after[..raw_after.len() - 1], "the owner's record is the application's byte for byte below the final byte's padding (the writer pads the final byte with zeros, the application's save with ones)");
    let tz = raw_written[raw_written.len() - 1].trailing_zeros().min(7);
    let mask = 0xFFu8 << tz;
    assert_eq!(raw_written[raw_written.len() - 1] & mask, raw_after[raw_after.len() - 1] & mask, "the final byte's written bits are the application's");
}
