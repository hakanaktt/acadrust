//! The site-container topology census over the Civil Tutorials Drawings
//! corpus (the D013 reproducible reference corpus).
//!
//! Env-gated: runs only when `ACADRUST_CORPUS_DIR` points at the corpus
//! folder. The census gate: the decode counts must not drift — every
//! `AECC_FEATURE_STYLE` container of the 1,405-record corpus decodes or
//! refuses exactly as recorded, and the corridor-target containers with
//! the slots-above edges head (the container-unknowns inventory's
//! 2026-12-01 finding, 39 records over 23 drawings) decode with their
//! recorded edge ids.
#![cfg(feature = "civil")]

use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DwgReader};
use std::collections::BTreeMap;
use std::path::Path;

/// The corridor-target containers with the slots-above edges head
/// (`BL 1, BL slots`, ids above the head word): drawing, record handle,
/// the recorded edge ids in slot order.
const SLOTS_ABOVE_TARGETS: &[(&str, u64, &[i32])] = &[
    ("Assembly-2a.dwg", 0x1494, &[1, 2, 4]),
    ("Assembly-2b.dwg", 0x1494, &[1, 2, 4]),
    ("Assembly-2c.dwg", 0x1494, &[1, 2, 4]),
    ("Corridor-2a.dwg", 0x132a, &[1, 2, 3]),
    ("Corridor-2a.dwg", 0x1331, &[5, 6, 7]),
    ("Corridor-2b.dwg", 0x132a, &[1, 2, 3]),
    ("Corridor-2b.dwg", 0x1331, &[5, 6, 7]),
    ("Corridor-3a.dwg", 0x14b6, &[1, 2, 3]),
    ("Corridor-3a.dwg", 0x14c1, &[5, 6, 7]),
    ("Corridor-3b.dwg", 0x14b6, &[1, 2, 3]),
    ("Corridor-3b.dwg", 0x14c1, &[5, 6, 7]),
    ("Corridor-4a.dwg", 0x14d5, &[1, 2, 3]),
    ("Corridor-4a.dwg", 0x14e0, &[5, 6, 7]),
    ("Corridor-5a.dwg", 0x14fe, &[1, 2, 3]),
    ("Corridor-5a.dwg", 0x1509, &[5, 6, 7]),
    ("Corridor-5b.dwg", 0x1716, &[1, 2, 3]),
    ("Corridor-5b.dwg", 0x1721, &[5, 6, 7]),
    ("Corridor-5c.dwg", 0x16e0, &[1, 2, 3]),
    ("Corridor-5c.dwg", 0x16eb, &[5, 6, 7]),
    ("Earthworks-1.dwg", 0x12b3, &[1, 2, 3]),
    ("Earthworks-1.dwg", 0x12be, &[5, 6, 7]),
    ("Earthworks-2.dwg", 0x12b3, &[1, 2, 3]),
    ("Earthworks-2.dwg", 0x12be, &[5, 6, 7]),
    ("Mass Haul-1.dwg", 0x52f3, &[1, 2, 4]),
    ("Mass Haul-2.dwg", 0x52f3, &[1, 2, 4]),
    ("Part Builder-3a.dwg", 0x483b, &[3, 4]),
    ("Part Builder-3b.dwg", 0x4869, &[3, 4]),
    ("Plan Production-Section Sheets-Create.dwg", 0x12b3, &[1, 2, 3]),
    ("Plan Production-Section Sheets-Create.dwg", 0x12be, &[5, 6, 7]),
    ("Sections-Data-Band.dwg", 0x12b3, &[1, 2, 3]),
    ("Sections-Data-Band.dwg", 0x12be, &[5, 6, 7]),
    ("Sections-Grade-Label.dwg", 0x12b3, &[1, 2, 3]),
    ("Sections-Grade-Label.dwg", 0x12be, &[5, 6, 7]),
    ("Sections-Project-Objects.dwg", 0x63a2, &[1, 2, 3]),
    ("Sections-Project-Objects.dwg", 0x63ab, &[5, 6, 7]),
    ("Sections-Sample-Lines-Create.dwg", 0x12b3, &[1, 2, 3]),
    ("Sections-Sample-Lines-Create.dwg", 0x12be, &[5, 6, 7]),
    ("Sections-Views-Create.dwg", 0x12b3, &[1, 2, 3]),
    ("Sections-Views-Create.dwg", 0x12be, &[5, 6, 7]),
];

/// The recorded corpus census (the 2026-12-01 run): 1,405
/// `AECC_FEATURE_STYLE` container objects, 587 with a decoded topology
/// (548 before the slots-above admission + the 39 corridor-target
/// records), 818 refusing (the recorded refusals: the no-anchor style
/// forms and the parcel-interaction sites).
const CENSUS_TOTAL: usize = 1405;
const CENSUS_SOME: usize = 587;
const CENSUS_NONE: usize = 818;

#[test]
fn the_site_container_topology_census_holds() {
    let Some(dir) = std::env::var_os("ACADRUST_CORPUS_DIR") else {
        return;
    };
    let dir = Path::new(&dir);
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .expect("corpus dir")
        .filter_map(|e| {
            let p = e.ok()?.path();
            let n = p.to_string_lossy().to_string();
            n.ends_with(".dwg").then_some(n)
        })
        .collect();
    files.sort();

    // Every container's topology decode, keyed by (file, handle).
    let mut decodes: BTreeMap<(String, u64), Option<Vec<i32>>> = BTreeMap::new();
    let (mut total, mut some, mut none) = (0usize, 0usize, 0usize);
    for f in &files {
        let name = Path::new(f).file_name().unwrap().to_string_lossy().to_string();
        let mut reader = DwgReader::from_file(Path::new(f)).expect("open");
        let doc: CadDocument = reader.read().expect("read");
        let mut handles: Vec<u64> = doc
            .objects
            .values()
            .filter_map(|o| match o {
                ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE" => Some(a.handle.value()),
                _ => None,
            })
            .collect();
        handles.sort_unstable();
        for h in handles {
            total += 1;
            let topo = doc
                .objects
                .values()
                .find_map(|o| match o {
                    ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE" && a.handle.value() == h => Some(a.topology()),
                    _ => None,
                })
                .expect("the handle's object");
            match topo {
                Some(t) => {
                    some += 1;
                    decodes.insert((name.clone(), h), Some(t.edge_ids));
                }
                None => {
                    none += 1;
                    decodes.insert((name.clone(), h), None);
                }
            }
        }
    }
    assert_eq!(total, CENSUS_TOTAL, "the container record count");
    assert_eq!(some, CENSUS_SOME, "the decoded topologies");
    assert_eq!(none, CENSUS_NONE, "the recorded refusals");

    // The 39 corridor-target containers: all decode, with their recorded
    // edge ids in slot order.
    assert_eq!(SLOTS_ABOVE_TARGETS.len(), 39, "the inventory's record count");
    for (file, handle, ids) in SLOTS_ABOVE_TARGETS {
        let got = decodes
            .get(&((*file).to_string(), *handle))
            .unwrap_or_else(|| panic!("{file} {handle:#x}: no such container"));
        assert_eq!(got.as_deref(), Some(*ids), "{file} {handle:#x}");
    }
}
