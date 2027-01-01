//! The captured delete (the entdel capture's guarded d11subassembly pair,
//! `ENTDEL_d11subassembly_1.dwg` → `ENTDEL_d11subassembly_2.dwg`, the
//! application's own deletion of the "LaneSuperelevationAOR - Right"
//! subassembly at handle `ABCF`, the first of its class by handle order):
//! the application's after-file holds three `AECC_SUBASSEMBLY` where the
//! before-file holds four and moves no other class (the capture's served
//! census: `AeccDbSubassembly` 4→3); the object census moves nothing.
//! Two records name the removed subassembly back, and both are repaired
//! in the application's own reference forms: the assembly `A748`'s node
//! pairs — the pair that hangs the subassembly, (ABCF, 0), is dropped
//! and the pair that hung from it, (ABD0, ABCF), keeps its slot with
//! the handle zeroed, so `(ABCF, 0), (ABD0, ABCF), (ABD1, 0), (ABD2,
//! ABD1)` becomes `(ABD0, 0), (ABD1, 0), (ABD2, ABD1)` — and the
//! corridor `A76F` keeps every slot that named the subassembly with its
//! handle zeroed (the same reference count, equal strings).
//!
//! FIVE differences of the application's after-file are named and
//! skipped, each pinned by an assertion that turns red when someone
//! completes it (the crate carries them as the before-file does):
//!
//! 1. the assembly's rebuilt record keeps the dropped node's two empty
//!    text slots (the application drops them: the rebuilt record is the
//!    1018-byte pair-drop form, the application's is 1003 bytes, first
//!    divergence at byte 225);
//! 2. the corridor's rebuilt record stays TWO BYTES SHORT of the
//!    application's (the first divergence at byte 181733, the first
//!    zeroed slot): a payload zone the reader does not map — the same
//!    reference count and equal strings on both sides;
//! 3. the class's next subassembly `ABD0` carries a byte zone the
//!    application rewrites at the same length (3335 bytes, first
//!    difference at byte 29) — a field the reader does not map;
//! 4. the root settings node `8C` drops the subassembly from its
//!    object-side reference stream (10345 → 10323 bytes) — a repair the
//!    crate's writer cannot make yet;
//! 5. the catalog def node `DFB` (8945 bytes) and the feature style
//!    `A9B1` (1179 bytes) carry save-time stamp zones at unchanged
//!    length, the application re-stamps them on every save.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_subassembly;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The capture's own handles: the removed subassembly, the assembly and
/// the corridor that name it back, the class's next subassembly (the
/// application's same-length byte zone), and the three object-side
/// records (the root settings node, the catalog def node, the feature
/// style).
const TARGET: u64 = 0xABCF;
const ASSEMBLY: u64 = 0xA748;
const CORRIDOR: u64 = 0xA76F;
const NEXT_SUBASSEMBLY: u64 = 0xABD0;
const OTHER_SURVIVORS: [u64; 2] = [0xABD1, 0xABD2];
const ROOT_NODE: u64 = 0x8C;
const CATALOG_NODE: u64 = 0xDFB;
const FEATURE_STYLE: u64 = 0xA9B1;
const BEFORE: &str = "ENTDEL_d11subassembly_1.dwg";
const AFTER: &str = "ENTDEL_d11subassembly_2.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// The arch entity's whole stored record at `handle`.
fn record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone(),
            _ => None,
        },
        _ => None,
    }
}

/// The arch object's whole stored record at `handle`.
fn object_record_of(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => a.raw_dwg_data.clone(),
        _ => None,
    }
}

/// The whole-file AECC entity census lines ("CLASS HANDLE"), over every
/// entity, as the application's census files carry them.
fn census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => {
                    Some(format!("{} {:X}", a.dxf_name, x.common.handle.value()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The whole-file AECC object census lines ("CLASS HANDLE owner=.."),
/// as the capture's decode carries them.
fn object_census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.objects
        .iter()
        .filter_map(|(h, o)| match o {
            ObjectType::Civil(a) if a.dxf_name.starts_with("AECC") => Some(format!(
                "{} {:X} owner={:X} reactors={:?} xdict={:?}",
                a.dxf_name,
                h.value(),
                a.owner.value(),
                a.reactors.iter().map(|r| format!("{:X}", r.value())).collect::<Vec<_>>(),
                a.xdictionary_handle.map(|d| format!("{:X}", d.value())),
            )),
            _ => None,
        })
        .collect()
}

/// The per-class handle census (class -> sorted handles).
fn class_census(doc: &CadDocument) -> BTreeMap<String, Vec<u64>> {
    let mut map: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                map.entry(a.dxf_name.clone()).or_default().push(x.common.handle.value());
            }
        }
    }
    map.values_mut().for_each(|v| {
        v.sort_unstable();
    });
    map
}

/// The entities whose reference streams name `handle`.
fn entities_naming(doc: &CadDocument, handle: u64) -> BTreeSet<u64> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a)
                    if a.typed_handles().iter().any(|(h, _)| *h == handle) =>
                {
                    Some(x.common.handle.value())
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn the_captured_delete_leaves_the_application_s_shape() {
    let Some(cap) = std::env::var_os("ENTDEL_CAP_DIR").map(PathBuf::from) else {
        eprintln!("ENTDEL_CAP_DIR unset: the captured-delete proof is skipped");
        return;
    };

    // The capture's stages, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for name in [BEFORE, AFTER] {
        let got = md5_hex(&std::fs::read(cap.join(name)).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(name) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let before = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    let after = DwgReader::from_file(cap.join(AFTER)).unwrap().read().unwrap();

    // THE COMPARISON SIDE, asserted on the application's own stage: the
    // subassembly goes, the class moves 4→3, every other class holds
    // its handles, the object census moves nothing, and the repaired
    // survivors carry the application's own forms.
    assert!(
        record_of(&before, TARGET).is_some() && record_of(&after, TARGET).is_none(),
        "the subassembly {TARGET:X} is in the before-file and gone from the application's after-file"
    );
    let (cb, ca) = (class_census(&before), class_census(&after));
    assert_eq!(
        cb.get("AECC_SUBASSEMBLY").map(Vec::as_slice).unwrap_or(&[]).len(),
        4,
        "the before-file holds four subassemblies"
    );
    assert_eq!(
        ca.get("AECC_SUBASSEMBLY").map(Vec::as_slice).unwrap_or(&[]),
        &[NEXT_SUBASSEMBLY, 0xABD1, 0xABD2],
        "the application's after-file holds the three survivors by handle"
    );
    for (class, handles) in &cb {
        if class == "AECC_SUBASSEMBLY" {
            continue;
        }
        assert_eq!(
            ca.get(class).map(Vec::as_slice).unwrap_or(&[]),
            handles,
            "no other class moves: {class}"
        );
    }
    assert_eq!(
        object_census_lines(&before),
        object_census_lines(&after),
        "the application's object census moves nothing"
    );
    let assembly_after = record_of(&after, ASSEMBLY).expect("the naming assembly survives");
    let corridor_after = record_of(&after, CORRIDOR).expect("the naming corridor survives");
    assert_eq!(assembly_after.len(), 1003, "the application repairs the assembly to 1003 bytes");
    assert_eq!(corridor_after.len(), 473284, "the application repairs the corridor to 473284 bytes");
    assert!(
        record_of(&after, NEXT_SUBASSEMBLY).as_deref() != record_of(&before, NEXT_SUBASSEMBLY).as_deref(),
        "named skip 2: the application rewrites a byte zone of the class's next subassembly at the same length"
    );
    assert_eq!(
        record_of(&after, NEXT_SUBASSEMBLY).as_deref().map(<[u8]>::len),
        record_of(&before, NEXT_SUBASSEMBLY).as_deref().map(<[u8]>::len),
        "named skip 2: the next subassembly's record keeps its length (3335 bytes)"
    );

    // THE WRITER over the application's stage 1: the census moves are
    // the application's, the survivors equal, and the four named
    // differences stay as the before-file carries them.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_subassembly(&mut doc, Handle::new(TARGET)).expect("the writer removes the subassembly");
    assert!(
        record_of(&doc, TARGET).is_none(),
        "the removed subassembly's record is gone"
    );
    assert_eq!(
        class_census(&doc),
        ca,
        "the rebuilt drawing's per-class census equals the application's after-file's"
    );
    assert_eq!(
        census_lines(&doc),
        census_lines(&after),
        "the rebuilt drawing's census lines equal the application's after-file's"
    );
    assert_eq!(
        object_census_lines(&doc),
        object_census_lines(&after),
        "the rebuilt drawing's object census equals the application's after-file's"
    );
    assert!(
        entities_naming(&doc, TARGET).is_empty(),
        "no surviving record names the removed subassembly back"
    );
    // The assembly, repaired by the pair drop: the application's
    // reference form, keeping the dropped node's two empty text slots
    // (named skip 1, pinned red when someone splices the node's body
    // out of the record).
    let assembly_rebuilt = record_of(&doc, ASSEMBLY).expect("the naming assembly survives");
    assert_eq!(
        assembly_rebuilt.len(),
        1018,
        "the rebuilt assembly is the pair-drop repair: 1018 bytes"
    );
    assert_ne!(
        assembly_rebuilt, assembly_after,
        "named skip 1: the rebuilt assembly stays 15 bytes above the application's record"
    );
    let assembly_divergence = assembly_rebuilt
        .iter()
        .zip(assembly_after.iter())
        .position(|(x, y)| x != y);
    assert_eq!(
        assembly_divergence,
        Some(225),
        "named skip 1: the divergence starts at the dropped node's first text slot (byte 225)"
    );
    // The corridor, repaired by the zeroed slots: the application's
    // reference form, two bytes short of its record (named skip 1,
    // pinned red when someone maps the payload zone).
    let corridor_rebuilt = record_of(&doc, CORRIDOR).expect("the corridor survives");
    assert_eq!(
        corridor_rebuilt.len(),
        473282,
        "the rebuilt corridor is the null-slot repair: 473282 bytes"
    );
    assert_ne!(
        corridor_rebuilt, corridor_after,
        "named skip 1: the rebuilt corridor stays two bytes short of the application's record"
    );
    let first_divergence = corridor_rebuilt
        .iter()
        .zip(corridor_after.iter())
        .position(|(x, y)| x != y);
    assert_eq!(
        first_divergence,
        Some(181733),
        "named skip 1: the divergence starts at the first zeroed slot (byte 181733)"
    );
    // The untouched survivors, byte for byte both ways.
    for h in OTHER_SURVIVORS {
        assert_eq!(
            record_of(&doc, h),
            record_of(&before, h),
            "the untouched subassembly {h:X} carries the before-file's record"
        );
        assert_eq!(
            record_of(&doc, h),
            record_of(&after, h),
            "the untouched subassembly {h:X} equals the application's record"
        );
    }
    // Named skip 2, pinned: the rebuilt next subassembly keeps the
    // before-file's bytes (red when someone reproduces the application's
    // same-length rewrite).
    assert_eq!(
        record_of(&doc, NEXT_SUBASSEMBLY),
        record_of(&before, NEXT_SUBASSEMBLY),
        "named skip 2: the rebuilt next subassembly keeps the before-file's record"
    );
    // Named skips 3 and 4, pinned: the object-side records keep the
    // before-file's bytes (red when the crate repairs an object's
    // reference stream or re-stamps the volatile zones).
    assert_eq!(
        object_record_of(&doc, ROOT_NODE),
        object_record_of(&before, ROOT_NODE),
        "named skip 3: the rebuilt root settings node keeps the before-file's record"
    );
    assert_ne!(
        object_record_of(&after, ROOT_NODE),
        object_record_of(&before, ROOT_NODE),
        "named skip 3: the application's root settings node drops the subassembly (10345 → 10323 bytes)"
    );
    for (h, name) in [(CATALOG_NODE, "catalog def node"), (FEATURE_STYLE, "feature style")] {
        assert_eq!(
            object_record_of(&doc, h),
            object_record_of(&before, h),
            "named skip 4: the rebuilt {name} keeps the before-file's record"
        );
        assert_eq!(
            object_record_of(&after, h).as_deref().map(<[u8]>::len),
            object_record_of(&before, h).as_deref().map(<[u8]>::len),
            "named skip 4: the application's {name} is re-stamped at unchanged length"
        );
    }

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL11_subassembly_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        census_lines(&after),
        "the crate file's census equals the application's after-file census"
    );
    assert_eq!(
        object_census_lines(&back),
        object_census_lines(&after),
        "the crate file's object census equals the application's after-file's"
    );
    assert_eq!(
        record_of(&back, ASSEMBLY),
        Some(assembly_rebuilt),
        "the crate file carries the rebuilt pair-drop assembly record"
    );

    // The writer's named refusals: the removed subassembly again, a
    // record of another class, a naming entity of a third class, and a
    // record that no longer re-encodes bit for bit.
    let gone = remove_subassembly(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed subassembly is refused by name, got {gone:?}"
    );
    let other_class = remove_subassembly(&mut doc, Handle::new(ASSEMBLY));
    assert!(
        matches!(other_class, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {other_class:?}"
    );
    let mut renamed = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match renamed.get_entity_mut(Handle::new(CORRIDOR)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The corridor renamed to a third class: the naming
                // record is one the captured delete has no repair for,
                // the writer refuses.
                a.dxf_name = "AECC_ALIGNMENT".to_string();
            }
            _ => panic!("the corridor is not an arch record"),
        },
        _ => panic!("the corridor is missing"),
    }
    let third_class = remove_subassembly(&mut renamed, Handle::new(TARGET));
    assert!(
        matches!(third_class, Err(acadrust::error::DxfError::Parse(_))),
        "a naming entity of a third class is refused by name, got {third_class:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(TARGET)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the subassembly's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the subassembly is not an arch record"),
        },
        _ => panic!("the subassembly is missing"),
    }
    let unencodable = remove_subassembly(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
