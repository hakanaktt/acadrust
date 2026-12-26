//! The lane's staged 19-C create drawing (the app-leg's deliverable):
//! the crate's `add_intersection_with` on a synthetic two-road doc —
//! the create mints the location label with the intersection. Skipped
//! without `EW_STAGED_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::{add_alignment, add_intersection_with, add_profile, IntersectionOffsets};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::{DxfVersion, Vector2};

fn aec_census(doc: &acadrust::CadDocument) -> Vec<(String, usize)> {
    let mut counts = std::collections::BTreeMap::new();
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                if a.dxf_name.starts_with("AECC_") {
                    *counts.entry(a.dxf_name.clone()).or_insert(0usize) += 1;
                }
            }
        }
    }
    counts.into_iter().collect()
}

#[test]
fn staged_create_drawing() {
    let Some(out) = std::env::var_os("EW_STAGED_DIR").map(std::path::PathBuf::from) else {
        eprintln!("EW_STAGED_DIR unset: the staged create drawing is skipped");
        return;
    };
    let v = Vector2::new;
    let mut doc = acadrust::CadDocument::new();
    doc.version = DxfVersion::AC1032;
    let a = add_alignment(&mut doc, "Road A", &[v(0.0, 0.0), v(200.0, 0.0)], None).unwrap();
    let b = add_alignment(&mut doc, "Road B", &[v(100.0, -100.0), v(100.0, 100.0)], None).unwrap();
    let pa = add_profile(&mut doc, a, "PA", &[v(0.0, 10.0), v(200.0, 12.0)], &[], None).unwrap();
    let pb = add_profile(&mut doc, b, "PB", &[v(0.0, 11.0), v(100.0, 11.0)], &[], None).unwrap();
    let i = add_intersection_with(
        &mut doc,
        "ECAP Kreuzung",
        a,
        pa,
        b,
        pb,
        ["__Beispiel Kreuzung DE.xml", "<dir>/__Beispiel Kreuzung DE.xml"],
        Some(IntersectionOffsets::default()),
        None,
    )
    .unwrap();
    let path = out.join("EW19c_crate.dwg");
    DwgWriter::write_to_file(&path, &doc).unwrap();

    // The create's read-back: the intersection and its location label
    // are there (the app-leg's registered census is pinned from this
    // dump BEFORE the leg runs).
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    println!("CENSUS-DUMP {:?}", aec_census(&back));
    let EntityType::Extended(x) = back.get_entity(i).unwrap() else { panic!("the intersection is missing") };
    let ExtendedEntityData::Civil(ix) = &x.data else { panic!("the intersection is not a civil record") };
    assert_eq!(ix.dxf_name, "AECC_INTERSECTION");
    assert_eq!(ix.decode().strings[2], "ECAP Kreuzung");
    let labels = back
        .entities()
        .filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(l) if l.dxf_name == "AECC_INTERSECTION_LOCATION_LABEL")))
        .count();
    assert_eq!(labels, 1, "the create mints exactly one location label");
    println!("staged {}", path.display());
}
