//! The corpus sweep of the VALIGNMENT station-type label groups: the
//! three station-type classes (station, minor station, horizontal
//! geometry point) decode through the public readers once they are
//! registered (see `ENTITY_CLASSES`), and the curve family's decode does
//! not drift.
//!
//! Oracle: the Civil Tutorials Drawings corpus (D013) — every
//! `AECC_VALIGNMENT_*_LABEL_GROUP` record across its drawings. Runs when
//! `ACADRUST_CIVIL_TUTORIALS_DIR` is set.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::CivilKind;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

#[test]
fn corpus_valignment_station_types_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
        println!("ACADRUST_CIVIL_TUTORIALS_DIR not set — nothing to sweep");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("corpus directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "dwg"))
        .collect();
    files.sort();
    let mut station = 0usize;
    let mut minor = 0usize;
    let mut hgeompoint = 0usize;
    let mut curves = 0usize;
    let mut failures = 0usize;
    for path in &files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let mut reader = match DwgReader::from_file(path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("FAIL {name}: open: {e}");
                failures += 1;
                continue;
            }
        };
        let doc = match reader.read() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("FAIL {name}: parse: {e}");
                failures += 1;
                continue;
            }
        };
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if !a.dxf_name.starts_with("AECC_VALIGNMENT_") || !a.dxf_name.ends_with("_LABEL_GROUP") {
                continue;
            }
            let at = |what: &str| {
                panic!("{name} {} {:#x}: {what}", a.dxf_name, x.common.handle.value());
            };
            // Every VALIGNMENT label group is a registered Label and its
            // settings read (the zero-drift pin for the curve family, the
            // decode pin for the station family).
            if a.civil_kind() != Some(CivilKind::Label) {
                at("not a registered Label class");
            }
            let Some(_anchor) = a.label_dimension_anchor() else {
                panic!("{name} {} {:#x}: settings do not read", a.dxf_name, x.common.handle.value());
            };
            match a.dxf_name.as_str() {
                "AECC_VALIGNMENT_STATION_LABEL_GROUP" => {
                    let stations = a.label_stations();
                    assert!(!stations.is_empty(), "{name}: no stations");
                    let mut sorted = stations.clone();
                    sorted.sort_by(|x, y| x.partial_cmp(y).unwrap());
                    assert_eq!(sorted, stations, "{name}: stations do not ascend");
                    station += 1;
                }
                "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP" => {
                    let stations = a.label_stations();
                    assert!(!stations.is_empty(), "{name}: no stations");
                    let mut sorted = stations.clone();
                    sorted.sort_by(|x, y| x.partial_cmp(y).unwrap());
                    assert_eq!(sorted, stations, "{name}: stations do not ascend");
                    minor += 1;
                }
                "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP" => {
                    assert!(a.label_stations().is_empty(), "{name}: station key in a geometry point group");
                    hgeompoint += 1;
                }
                _ => curves += 1,
            }
        }
    }
    assert_eq!(station, 12, "12 station groups expected");
    assert_eq!(minor, 5, "5 minor station groups expected");
    assert_eq!(hgeompoint, 43, "43 geometry point groups expected");
    assert_eq!(curves, 255, "the curve family must not drift (255 records)");
    assert_eq!(failures, 0, "every corpus file must open and parse");
    println!(
        "swept: station {station}, minor station {minor}, geometry point {hgeompoint}, curve family {curves}, failures {failures}"
    );
    swept_refs(hgeompoint - 9); // the 34 six-label groups; the 9 zero-label ones carry no refs
}

/// Every six-label geometry point group's labels carry one of the two
/// reference signatures the fixture pin names (see
/// `geometry_point_label_refs_pin`): two curves' begin and end plus the
/// alignment's begin and end, in the drawing's own element numbering;
/// the zero-label groups carry none.
fn swept_refs(expect_hgeom: usize) {
    let dir = std::env::var("ACADRUST_CIVIL_TUTORIALS_DIR").expect("corpus directory");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("corpus directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "dwg"))
        .collect();
    files.sort();
    const CURVE: [(i32, u32, f64); 4] = [
        (2, 0x0400_D053, 0.0),
        (2, 0x0400_D054, 1.0),
        (4, 0x0400_D053, 0.0),
        (4, 0x0400_D054, 1.0),
    ];
    const ENDS: [(i32, u32, f64); 2] = [(1, 0x0200_D004, 0.0), (5, 0x0200_D005, 1.0)];
    const ENDS_SWAPPED: [(i32, u32, f64); 2] = [(1, 0x0200_D005, 1.0), (5, 0x0200_D004, 0.0)];
    let sort = |v: &mut Vec<(i32, u32, f64)>| {
        v.sort_by(|a, b| (a.0, a.1, a.2.total_cmp(&b.2)).cmp(&(b.0, b.1, b.2.total_cmp(&a.2))))
    };
    let mut checked = 0;
    for path in &files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        let Ok(mut reader) = DwgReader::from_file(path) else { continue };
        let Ok(doc) = reader.read() else { continue };
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name != "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP" {
                continue;
            }
            let mut refs: Vec<(i32, u32, f64)> = a
                .label_geometry_point_refs()
                .into_iter()
                .map(|r| (r.index, r.property, r.flag))
                .collect();
            sort(&mut refs);
            if refs.is_empty() {
                continue;
            }
            let mut standard = CURVE.to_vec();
            standard.extend_from_slice(&ENDS);
            sort(&mut standard);
            let mut swapped = CURVE.to_vec();
            swapped.extend_from_slice(&ENDS_SWAPPED);
            sort(&mut swapped);
            assert!(
                refs == standard || refs == swapped,
                "{name} {}: unexpected reference signature {refs:?}",
                x.common.handle.value()
            );
            checked += 1;
        }
    }
    assert_eq!(checked, expect_hgeom, "every labeled geometry point group checked");
}
