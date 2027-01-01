//! The captured delete (the entdel capture's guarded d11assembly pair,
//! `ENTDEL_d11assembly_1.dwg` → `ENTDEL_d11assembly_2.dwg`, the
//! application's own deletion of the "Through Road" assembly at handle
//! `164D`): the application's after-file holds ONE `AECC_ASSEMBLY`
//! where the before-file holds two, and TWENTY-TWO `AECC_SUBASSEMBLY`
//! where the before-file holds thirty-two — the assembly AND the ten
//! members its node pairs name (`1BA0`–`1BA9`) go together, the whole
//! family in one deletion (the object census moves nothing; no record
//! is added). The family's only other namer is the corridor `14DB`
//! built over the assembly, and the application GUTS it (1 233 858 →
//! 985 bytes): its baselines and regions were built from the members,
//! and with the family gone the gutted remainder is what survives. The
//! other assembly `17D7` and its twenty-two members carry byte for bit
//! through the application's save.
//!
//! THREE differences of the application's after-file are named and
//! skipped, each pinned by an assertion that turns red when someone
//! completes it (the crate carries them as the before-file does):
//!
//! 1. the corridor's gut: the rebuilt file keeps the corridor's
//!    before-file record, references to the removed family included —
//!    the application's after-file holds the 985-byte gutted form;
//! 2. the root settings node `B8` drops the family from its
//!    object-side reference stream (9970 → 9730 bytes) — a repair the
//!    crate's writer cannot make yet;
//! 3. the catalog def node `1138` carries a same-length save-time
//!    stamp zone (3224 bytes), the application re-stamps it on every
//!    save.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_assembly;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The capture's own handles: the removed assembly, the survivor, the
/// corridor built over it, the ten members its node pairs name, and the
/// two object-side records (the root settings node, the catalog def
/// node).
const TARGET: u64 = 0x164D;
const SURVIVOR: u64 = 0x17D7;
const CORRIDOR: u64 = 0x14DB;
const MEMBERS: [u64; 10] = [0x1BA0, 0x1BA1, 0x1BA2, 0x1BA3, 0x1BA4, 0x1BA5, 0x1BA6, 0x1BA7, 0x1BA8, 0x1BA9];
const FIRST_SURVIVING_MEMBER: u64 = 0x1BAA;
const ROOT_NODE: u64 = 0xB8;
const CATALOG_NODE: u64 = 0x1138;
const BEFORE: &str = "ENTDEL_d11assembly_1.dwg";
const AFTER: &str = "ENTDEL_d11assembly_2.dwg";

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

/// The class -> sorted handles census.
fn class_census(doc: &CadDocument) -> std::collections::BTreeMap<String, Vec<u64>> {
    let mut map: std::collections::BTreeMap<String, Vec<u64>> = std::collections::BTreeMap::new();
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                map.entry(a.dxf_name.clone()).or_default().push(x.common.handle.value());
            }
        }
    }
    for v in map.values_mut() {
        v.sort_unstable();
    }
    map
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
    // assembly AND its ten pair-named members go, the class moves
    // 2→1 and 32→22, no other class moves, the object census moves
    // nothing, and the corridor is the application's gutted form.
    assert!(
        record_of(&before, TARGET).is_some() && record_of(&after, TARGET).is_none(),
        "the assembly {TARGET:X} is in the before-file and gone from the application's after-file"
    );
    let (cb, ca) = (class_census(&before), class_census(&after));
    assert_eq!(
        ca.get("AECC_ASSEMBLY").map(Vec::as_slice).unwrap_or(&[]),
        &[SURVIVOR],
        "the application's after-file holds the survivor assembly only"
    );
    let removed_members: Vec<u64> = cb
        .get("AECC_SUBASSEMBLY")
        .zip(ca.get("AECC_SUBASSEMBLY"))
        .map(|(b, a)| b.iter().filter(|h| !a.contains(h)).copied().collect())
        .unwrap_or_default();
    assert_eq!(
        removed_members, MEMBERS,
        "the application removes exactly the ten members the node pairs name"
    );
    assert_eq!(ca.get("AECC_SUBASSEMBLY").map(Vec::as_slice).unwrap_or(&[]).len(), 22);
    let family: Vec<u64> = MEMBERS.iter().chain([&TARGET]).copied().collect();
    for (class, handles) in &cb {
        let kept: Vec<u64> = handles.iter().filter(|h| !family.contains(h)).copied().collect();
        assert_eq!(
            ca.get(class).map(Vec::as_slice).unwrap_or(&[]),
            &kept[..],
            "no other record moves: {class}"
        );
    }
    assert_eq!(
        object_census_lines(&before),
        object_census_lines(&after),
        "the application's object census moves nothing"
    );
    let corridor_after_len = record_of(&after, CORRIDOR).expect("the corridor survives").len();
    assert_eq!(
        corridor_after_len, 985,
        "named skip 1: the application guts the corridor built over the assembly (1233858 → 985 bytes)"
    );
    let root_before = object_record_of(&before, ROOT_NODE).expect("the root settings node");
    let root_after = object_record_of(&after, ROOT_NODE).expect("the root settings node survives");
    assert_eq!(
        (root_before.len(), root_after.len()),
        (9970, 9730),
        "named skip 2: the application's root settings node drops the family (9970 → 9730 bytes)"
    );

    // THE WRITER over the application's stage 1: the family goes (the
    // members derived from the node pairs), the census moves are the
    // application's, the other assembly and its members carry byte for
    // bit, and the three named differences stay as the before-file
    // carries them.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_assembly(&mut doc, Handle::new(TARGET)).expect("the writer removes the assembly and its members");
    assert!(
        record_of(&doc, TARGET).is_none(),
        "the removed assembly's record is gone"
    );
    for m in MEMBERS {
        assert!(
            record_of(&doc, m).is_none(),
            "the removed member {m:X}'s record is gone with the assembly"
        );
    }
    assert_eq!(
        class_census(&doc),
        ca,
        "the rebuilt drawing's per-class census equals the application's after-file's"
    );
    assert_eq!(
        census_lines(&doc),
        census_lines(&after),
        "the rebuilt drawing's census lines equal the application's after-file census"
    );
    assert_eq!(
        object_census_lines(&doc),
        object_census_lines(&after),
        "the rebuilt drawing's object census equals the application's after-file's"
    );
    // The survivor and its members, byte for byte both ways.
    assert_eq!(
        record_of(&doc, SURVIVOR),
        record_of(&after, SURVIVOR),
        "the surviving assembly carries the application's record byte for byte"
    );
    assert_eq!(
        record_of(&doc, SURVIVOR),
        record_of(&before, SURVIVOR),
        "the surviving assembly carries the before-file's record byte for byte"
    );
    assert_eq!(
        record_of(&doc, FIRST_SURVIVING_MEMBER),
        record_of(&after, FIRST_SURVIVING_MEMBER),
        "a surviving member carries the application's record byte for byte"
    );
    // Named skip 1, pinned: the rebuilt corridor keeps the before-file's
    // gutted-pending record (red when someone writes the gut).
    let corridor_rebuilt = record_of(&doc, CORRIDOR).expect("the corridor survives");
    assert_eq!(
        corridor_rebuilt.len(),
        1233858,
        "named skip 1: the rebuilt corridor keeps the before-file's record (1233858 bytes)"
    );
    assert_ne!(
        corridor_rebuilt,
        record_of(&after, CORRIDOR).expect("the corridor survives"),
        "named skip 1: the application's corridor is the 985-byte gutted form"
    );
    // Named skip 2, pinned: the rebuilt root settings node keeps the
    // before-file's bytes (red when the crate repairs an object's
    // reference stream).
    assert_eq!(
        object_record_of(&doc, ROOT_NODE),
        Some(root_before.clone()),
        "named skip 2: the rebuilt root settings node keeps the before-file's record"
    );
    // Named skip 3, pinned: the rebuilt catalog def node keeps the
    // before-file's bytes (red when someone reproduces the re-stamp).
    assert_eq!(
        object_record_of(&doc, CATALOG_NODE),
        object_record_of(&before, CATALOG_NODE),
        "named skip 3: the rebuilt catalog def node keeps the before-file's record"
    );
    assert_eq!(
        object_record_of(&after, CATALOG_NODE).as_deref().map(<[u8]>::len),
        object_record_of(&before, CATALOG_NODE).as_deref().map(<[u8]>::len),
        "named skip 3: the application's catalog def node is re-stamped at unchanged length"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL11_assembly_delete.dwg");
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
        object_record_of(&back, ROOT_NODE),
        Some(root_before),
        "the crate file carries the before-file's root settings node record"
    );

    // The writer's named refusals: the removed assembly again, a record
    // of another class, a member that is not a subassembly, a naming
    // entity of a third class, and a record that no longer re-encodes
    // bit for bit.
    let gone = remove_assembly(&mut doc, Handle::new(TARGET));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed assembly is refused by name, got {gone:?}"
    );
    let other_class = remove_assembly(&mut doc, Handle::new(FIRST_SURVIVING_MEMBER));
    assert!(
        matches!(other_class, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {other_class:?}"
    );
    let mut renamed_member = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match renamed_member.get_entity_mut(Handle::new(MEMBERS[0])) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // A member renamed to a third class: the family's
                // all-or-nothing bound refuses before anything goes.
                a.dxf_name = "AECC_ALIGNMENT".to_string();
            }
            _ => panic!("the member is not an arch record"),
        },
        _ => panic!("the member is missing"),
    }
    let not_a_subassembly = remove_assembly(&mut renamed_member, Handle::new(TARGET));
    assert!(
        matches!(not_a_subassembly, Err(acadrust::error::DxfError::Parse(_))),
        "a member that is not a subassembly is refused by name, got {not_a_subassembly:?}"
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
    let third_class = remove_assembly(&mut renamed, Handle::new(TARGET));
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
                let raw = a.raw_dwg_data.take().expect("the assembly's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the assembly is not an arch record"),
        },
        _ => panic!("the assembly is missing"),
    }
    let unencodable = remove_assembly(&mut broken, Handle::new(TARGET));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
