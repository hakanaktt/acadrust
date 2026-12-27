//! The captured delete (the entdel capture's guarded d16 pair,
//! `ENTDEL_d16_1.dwg` → `ENTDEL_d16_2.dwg`, the application's own
//! deletion of the pond at handle `71B4`, its class's only member): the
//! application's after-file holds ZERO `AECC_POND` — the absence IS the
//! comparison side — and none of the pond's nine family records: the
//! pond's extension dictionary (the handle after the entity's) and the
//! nine records it names (six component records, the drainage connector
//! and two schema-based records) all go with it. No surviving record
//! names the pond or a family record back (the only record that names
//! the pond back there, the drainage connector, is itself a family
//! record), and the after-file's model-space AECC census is empty. ONE
//! difference of the application's after-file is named and skipped,
//! pinned by an assertion that turns red when someone completes it: the
//! network part catalog def node `DFB` carries save-time stamps — the
//! same record length (6493 bytes), the same references, but eleven
//! byte zones of FILETIME-like values the application re-stamps on
//! every save (the capture's own decode). The crate leaves the node as
//! the before-file carries it; it is not a reference repair, so the
//! rebuilt file's structure is the application's and its catalog-cache
//! stamps are not.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails over
//! an empty folder. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::remove_pond;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The pond, its extension dictionary, the nine family records the
/// dictionary names, the style the pond's record points at, and the
/// volatile-stamped catalog node: the capture's own handles.
const POND: u64 = 0x71B4;
const XDICTIONARY: u64 = 0x71B5;
const FAMILY: [u64; 9] = [
    0x71B6, 0x71B7, 0x71B8, 0x71B9, 0x71BD, 0x71BE, 0x71BF, 0x71C0, 0x71C1,
];
const POND_STYLE: u64 = 0x70A9;
const CATALOG_NODE: u64 = 0xDFB;
const BEFORE: &str = "ENTDEL_d16_1.dwg";
const AFTER: &str = "ENTDEL_d16_2.dwg";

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

/// The whole-file model-space AECC census lines ("CLASS HANDLE"), as
/// the application's census files carry them.
fn census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.model_space_entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => Some(format!("{} {:X}", a.dxf_name, x.common.handle.value())),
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

/// The entities whose reference streams name `handle`.
fn entities_naming(doc: &CadDocument, handle: u64) -> BTreeSet<u64> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.typed_handles().iter().any(|(h, _)| *h == handle) => {
                    Some(x.common.handle.value())
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Whether any ARCH object names `named` back (owner, reactors or
/// reference stream), and whether any dictionary entry names it.
fn objects_naming(doc: &CadDocument, named: u64) -> BTreeSet<String> {
    doc.objects
        .iter()
        .filter_map(|(h, o)| {
            let names = match o {
                ObjectType::Civil(a) => {
                    a.owner.value() == named
                        || a.reactors.iter().any(|r| r.value() == named)
                        || a.typed_handles().iter().any(|(rh, _)| *rh == named)
                }
                ObjectType::Dictionary(d) => {
                    d.entries.iter().any(|(_, eh)| eh.value() == named)
                }
                _ => false,
            };
            names.then(|| format!("{:X} {}", h.value(), match o {
                ObjectType::Civil(a) => a.dxf_name.clone(),
                ObjectType::Dictionary(_) => "DICTIONARY".to_string(),
                _ => "other".to_string(),
            }))
        })
        .collect()
}

/// The dictionary entries of the object at `handle` ("key -> HEX").
fn dictionary_entries(doc: &CadDocument, handle: u64) -> Vec<String> {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Dictionary(d)) => d
            .entries
            .iter()
            .map(|(key, h)| format!("{key} -> {:X}", h.value()))
            .collect(),
        _ => Vec::new(),
    }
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
    // after-file holds no pond, no family record, no dictionary, no
    // model-space AECC entity at all, and no surviving record naming
    // the pond or a family record back. The before-file's dictionary
    // names exactly the nine family records — the reader's naming side
    // the writer walks.
    assert!(
        record_of(&before, POND).is_some() && record_of(&after, POND).is_none(),
        "the pond {POND:X} is in the before-file and gone from the application's after-file"
    );
    assert!(
        census_lines(&after).is_empty(),
        "the application's after-file holds no model-space AECC entity (the pond was the class's only member)"
    );
    assert!(
        before.objects.contains_key(&Handle::new(XDICTIONARY))
            && !after.objects.contains_key(&Handle::new(XDICTIONARY)),
        "the pond's extension dictionary {XDICTIONARY:X} is in the before-file and gone from the application's after-file"
    );
    let entries = dictionary_entries(&before, XDICTIONARY);
    assert_eq!(
        entries.len(),
        9,
        "the before-file's dictionary names exactly the nine family records, got {entries:?}"
    );
    for h in FAMILY {
        assert!(
            before.objects.contains_key(&Handle::new(h)) && !after.objects.contains_key(&Handle::new(h)),
            "the family record {h:X} is in the before-file and gone from the application's after-file"
        );
    }
    for h in FAMILY {
        assert!(
            entities_naming(&after, h).is_empty(),
            "no entity of the application's after-file names the removed family record {h:X} back"
        );
    }
    let app_after_naming = objects_naming(&after, POND);
    assert!(
        app_after_naming.is_empty(),
        "no object of the application's after-file names the pond back, got {app_after_naming:?}"
    );
    assert_ne!(
        object_record_of(&before, CATALOG_NODE),
        object_record_of(&after, CATALOG_NODE),
        "the application's save re-stamps the catalog node's volatile fields (the named skip)"
    );
    assert_eq!(
        object_record_of(&before, CATALOG_NODE).map(|r| r.len()),
        object_record_of(&after, CATALOG_NODE).map(|r| r.len()),
        "the catalog node's re-stamp moves no length (the volatile fields, not a repair)"
    );
    assert_eq!(
        object_record_of(&before, POND_STYLE),
        object_record_of(&after, POND_STYLE),
        "the pond's style record carries byte for bit"
    );

    // The application's own edit through the writer.
    let mut doc = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    remove_pond(&mut doc, Handle::new(POND)).expect("the writer removes the pond");

    // THE SHAPE: the census equal to the application's (empty), the
    // family records and the dictionary gone, the object census equal
    // to the application's, no record naming the pond back, and the
    // volatile catalog node carrying the before-file's bytes (the named
    // skip, pinned: when a lane reproduces the application's save-time
    // stamping, this assertion turns red and the record becomes the
    // application's bit for bit).
    assert_eq!(
        census_lines(&doc),
        census_lines(&after),
        "the rebuilt census equals the application's after-file census (empty)"
    );
    assert!(
        !doc.objects.contains_key(&Handle::new(XDICTIONARY)),
        "the rebuilt drawing holds no pond extension dictionary"
    );
    for h in FAMILY {
        assert!(
            !doc.objects.contains_key(&Handle::new(h)),
            "the rebuilt drawing holds none of the pond's family records ({h:X} gone)"
        );
    }
    assert_eq!(
        object_census_lines(&doc),
        object_census_lines(&after),
        "the rebuilt object census equals the application's after-file's"
    );
    let rebuilt_naming = objects_naming(&doc, POND);
    assert!(
        rebuilt_naming.is_empty(),
        "no record of the rebuilt drawing names the pond back, got {rebuilt_naming:?}"
    );
    assert_eq!(
        object_record_of(&doc, CATALOG_NODE),
        object_record_of(&before, CATALOG_NODE),
        "named skip: the rebuilt catalog node keeps the before-file's volatile bytes"
    );
    assert_eq!(
        object_record_of(&doc, POND_STYLE),
        object_record_of(&after, POND_STYLE),
        "the pond's style record carries byte for bit through the writer too"
    );

    // The crate file, written to the folder ENTDEL_CAP_OUT names (the
    // system temp folder without it), re-read: the same shape after the
    // save.
    let out_dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&out_dir).expect("the output folder is created");
    let out_path = out_dir.join("ENTDEL716_pond_delete.dwg");
    DwgWriter::write_to_file(&out_path, &doc).expect("the crate file writes");
    let back = DwgReader::from_file(&out_path).unwrap().read().unwrap();
    assert_eq!(
        census_lines(&back),
        census_lines(&after),
        "the crate file's census equals the application's after-file census (empty)"
    );
    assert_eq!(
        object_census_lines(&back),
        object_census_lines(&after),
        "the crate file's object census equals the application's after-file's"
    );
    assert!(
        !back.objects.contains_key(&Handle::new(XDICTIONARY)),
        "the crate file carries no pond extension dictionary after the save"
    );

    // The writer's named refusals: the removed pond again, a record of
    // another class, a pond whose extension dictionary is not one this
    // crate reads, and a record that no longer re-encodes bit for bit.
    let gone = remove_pond(&mut doc, Handle::new(POND));
    assert!(
        matches!(gone, Err(acadrust::error::DxfError::Parse(_))),
        "the removed pond is refused by name, got {gone:?}"
    );
    // The pond's style object is a record of another class (an AECC
    // object, not a pond entity): refused by name. This stage holds no
    // other entity at all — the pond was the drawing's only AECC entity.
    let other_class = remove_pond(&mut doc, Handle::new(POND_STYLE));
    assert!(
        matches!(other_class, Err(acadrust::error::DxfError::Parse(_))),
        "a record of another class is refused by name, got {other_class:?}"
    );
    let mut bare = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match bare.get_entity_mut(Handle::new(POND)) {
        Some(EntityType::Extended(x)) => {
            // The pond's extension dictionary anchor pointed at the pond
            // style object instead: the family carrier is gone, the
            // captured delete's form is not there, the writer refuses.
            x.common.xdictionary_handle = Some(Handle::new(POND_STYLE));
        }
        _ => panic!("the pond is missing"),
    }
    let no_family = remove_pond(&mut bare, Handle::new(POND));
    assert!(
        matches!(no_family, Err(acadrust::error::DxfError::Parse(_))),
        "a pond whose extension dictionary is not a dictionary is refused by name, got {no_family:?}"
    );
    let mut broken = DwgReader::from_file(cap.join(BEFORE)).unwrap().read().unwrap();
    match broken.get_entity_mut(Handle::new(POND)) {
        Some(EntityType::Extended(x)) => match &mut x.data {
            ExtendedEntityData::Civil(a) => {
                // The stored record truncated: the re-encode rebuilds the
                // record's tail (the handle stream), so the roundtrip is
                // no longer bit for bit and the qualification must refuse.
                let raw = a.raw_dwg_data.take().expect("the pond's stored record");
                a.raw_dwg_data = Some(raw[..raw.len() / 2].to_vec());
            }
            _ => panic!("the pond is not an arch record"),
        },
        _ => panic!("the pond is missing"),
    }
    let unencodable = remove_pond(&mut broken, Handle::new(POND));
    assert!(
        matches!(unencodable, Err(acadrust::error::DxfError::Parse(_))),
        "a record that does not re-encode is refused by name, got {unencodable:?}"
    );
}
