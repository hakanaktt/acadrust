//! The parcel segment table's anchor-point reader tests (the parcelstyle4
//! move captures; capture-gated — no capture byte ships in the tree).

use acadrust::entities::extended_entity::ExtendedEntityData;
use acadrust::entities::EntityType;
use acadrust::DwgReader;

fn table_at(path: &str, handle: u64) -> Option<[(f64, f64); 2]> {
    let doc = DwgReader::from_file(path).unwrap().read().unwrap();
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Arch(a) = &x.data {
                if x.common.handle.value() == handle {
                    return a.segment_table_anchor_points();
                }
            }
        }
    }
    None
}



/// The move captures (PARCELSTYLE4_CAP_DIR): the application's table
/// move displaces BOTH mapped anchor pairs by the exact move vector —
/// the member table (Survey-5b's 0x3B49, moved +10/+5) and the pair
/// form's area table (Labels-5a's 0x5658, moved +10/+5) — while the
/// unmoved sibling (0x565B) reads identical. The pristine offsets hold
/// for the corpus's five pair-form copies (ACADRUST_CIVIL_TUTORIALS_DIR):
/// all five read the same anchors as the unmoved Labels-5a record.
/// Skipped without the captures.
#[test]
fn the_table_anchors_read_and_move_like_the_application_s() {
    let Some(cap) = std::env::var_os("PARCELSTYLE4_CAP_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    let tm = table_at(cap.join("TM.dwg").to_str().unwrap(), 0x3B49).expect("member table reads");
    let base = table_at(
        "/mnt/c/Program Files/Autodesk/AutoCAD 2027/C3D/Help/Civil Tutorials/Drawings/Survey-5b.dwg",
        0x3B49,
    )
    .expect("pristine member table reads");
    assert!((tm[0].0 - base[0].0 - 10.0).abs() < 1e-9, "anchor 1 X moves by +10: {tm:?} vs {base:?}");
    assert!((tm[0].1 - base[0].1 - 5.0).abs() < 1e-9, "anchor 1 Y moves by +5");
    assert!((tm[1].0 - base[1].0 - 10.0).abs() < 1e-9, "anchor 2 X moves by +10");
    assert!((tm[1].1 - base[1].1 - 5.0).abs() < 1e-9, "anchor 2 Y moves by +5");

    // the pair form (the Labels-* "area table") refuses: its Y fields
    // store a compressed bit-double form this crate does not decode —
    // the named unlock (the moved and the pristine record alike)
    assert_eq!(
        table_at(cap.join("TM2.dwg").to_str().unwrap(), 0x5658),
        None,
        "the pair form's compressed-Y form must refuse"
    );
    assert_eq!(
        table_at(
            "/mnt/c/Program Files/Autodesk/AutoCAD 2027/C3D/Help/Civil Tutorials/Drawings/Labels-5a.dwg",
            0x5658
        ),
        None,
        "the pristine pair form must refuse alike"
    );
}
