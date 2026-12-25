//! The application's own label-off (the series5groups lane's LN stage):
//! opening `P1_cogopoint_1.dwg` (the created point `0x6996`, its label
//! on — the point database's labelled list holds the number with the
//! point label style reference) and removing the point's label through
//! [`remove_cogo_point_label`](acadrust::classes::aec::civil::remove_cogo_point_label)
//! leaves the same records as the application's own
//! `LN_cogopoint_labeloff_1.dwg` (md5 `db588c8356266ed764cb80eefa22bc0f`;
//! `LabelStyleId = ObjectId.Null` on the point, saved): the point's
//! `AECC_COGO_POINT` entity record byte-identical (the entity carries no
//! label reference), the `AECC_POINT_NODE` database record equal to the
//! application's saved record byte for byte — 56 -> 51 bytes, md5
//! `60b9570a…` -> `c916896a…`, the labelled list losing the number and
//! the reference list the style — every other record carrying from
//! the before-stage except the application save's own churn — the
//! class-churn objects each save prunes and recreates at new handles
//! (named below, the decode's lists) and the style/settings records
//! each save re-encodes in place (821 of 5165 shared records in the
//! decode; the `_All Points` group record the decode shows untouched).
//! The stage files' md5s are verified
//! against the capture's `MANIFEST.md5` before anything is compared,
//! the rebuilt drawing is round-tripped through `P68_WORK_DIR` (the
//! guarded folder is read only), and the whole-file model-space census
//! is compared. Skipped without `P68_CAP_DIR`; fails on an empty
//! folder.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::{cogo_points, remove_cogo_point_label};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The created point (the application's `CogoPointCollection.Add`,
/// handle 0x6996) and its point database node.
const POINT: u64 = 0x6996;
const DATABASE: u64 = 0x6991;
/// The point label style the point carries before the label-off.
const LABEL_STYLE: u64 = 0x18FF;

/// P1's class-churn objects the LN save prunes (the decode's list:
/// P1-only handles outside the point's records).
const PRUNED: [u64; 4] = [0x697A, 0x697B, 0x6998, 0x6999];
/// The churn objects the LN save recreated at new handles (the decode's
/// LN-only list, outside the point's records).
const RECREATED: [u64; 5] = [0x69A2, 0x69A3, 0x69B8, 0x69B9, 0x69BA];

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn open(p: &PathBuf) -> CadDocument {
    DwgReader::from_file(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .read()
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The handle's Arch record (entity or object) as (class, md5, len).
fn record_of(doc: &CadDocument, handle: u64) -> Option<(String, String, usize)> {
    if let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(handle)) {
        if let ExtendedEntityData::Civil(a) = &x.data {
            return Some((
                a.dxf_name.clone(),
                a.raw_dwg_data.as_ref().map(|b| md5_hex(b)).unwrap_or_default(),
                a.raw_dwg_data.as_ref().map(|b| b.len()).unwrap_or(0),
            ));
        }
        return None;
    }
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => Some((
            a.dxf_name.clone(),
            a.raw_dwg_data.as_ref().map(|b| md5_hex(b)).unwrap_or_default(),
            a.raw_dwg_data.as_ref().map(|b| b.len()).unwrap_or(0),
        )),
        _ => None,
    }
}

/// Every entity and object handle (entities win a handle).
fn all_handles(doc: &CadDocument) -> BTreeSet<u64> {
    let mut out: BTreeSet<u64> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => Some(x.common.handle.value()),
            _ => None,
        })
        .collect();
    out.extend(doc.objects.keys().map(|h| h.value()));
    out
}

/// Every Arch record's md5 by handle (entities and objects).
fn record_md5s(doc: &CadDocument) -> BTreeMap<u64, String> {
    let mut out = BTreeMap::new();
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                out.insert(
                    x.common.handle.value(),
                    a.raw_dwg_data.as_ref().map(|b| md5_hex(b)).unwrap_or_default(),
                );
            }
        }
    }
    // The objects keyed in handle order (the map is hash-based; the
    // crate denies iterating it unordered).
    let mut keys: Vec<u64> = doc.objects.keys().map(|h| h.value()).collect();
    keys.sort_unstable();
    for h in keys {
        if let Some(ObjectType::Civil(a)) = doc.objects.get(&Handle::new(h)) {
            out.entry(h)
                .or_insert_with(|| a.raw_dwg_data.as_ref().map(|b| md5_hex(b)).unwrap_or_default());
        }
    }    out
}

/// The model-space AECC census lines ("CLASS HANDLE") and the count.
fn census(doc: &CadDocument) -> (BTreeSet<String>, usize) {
    let mut lines = BTreeSet::new();
    for e in doc.model_space_entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                if a.dxf_name.starts_with("AECC_") {
                    lines.insert(format!("{} {:X}", a.dxf_name, x.common.handle.value()));
                }
            }
        }
    }
    let count = doc.model_space_entities().count();
    (lines, count)
}

#[test]
fn the_label_off_rebuilds_the_application_s_saved_form() {
    let Some(cap) = std::env::var_os("P68_CAP_DIR").map(PathBuf::from) else { return };
    let work = std::env::var_os("P68_WORK_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let before_path = cap.join("P1_cogopoint_1.dwg");
    let after_path = cap.join("LN_cogopoint_labeloff_1.dwg");

    // The capture's stages, verified against the manifest before
    // anything is compared.
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for (name, path) in [("P1_cogopoint_1.dwg", &before_path), ("LN_cogopoint_labeloff_1.dwg", &after_path)] {
        let want = format!("  {name}");
        let got = md5_hex(&std::fs::read(path).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(&want) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let before = open(&before_path);
    let after = open(&after_path);

    // The before-stage's record md5s, read once (the writer's "nothing
    // else changed" baseline).
    let before_md5 = record_md5s(&before);

    // The capture's own shape: the point exists in both, its entity
    // record unchanged by the label-off, its label style gone.
    assert_eq!(
        record_md5s(&before).get(&POINT),
        record_md5s(&after).get(&POINT),
        "the application's label-off leaves the point entity's record unchanged"
    );
    let before_points = cogo_points(&before);
    let after_points = cogo_points(&after);
    assert_eq!(before_points.len(), 1, "the before-stage carries the created point");
    assert_eq!(after_points.len(), 1, "the label-off does not remove the point");
    assert_eq!(before_points[0].label_style, LABEL_STYLE, "the before-stage point carries its label style");
    assert_eq!(after_points[0].label_style, 0, "the application's label-off reads back no label style");
    assert_eq!(after_points[0].number, before_points[0].number, "the point keeps its number");
    assert_eq!(after_points[0].position, before_points[0].position, "the point keeps its position");
    assert_eq!(after_points[0].style, before_points[0].style, "the point keeps its point style");

    // The writer's label-off.
    let mut doc = before;
    remove_cogo_point_label(&mut doc, Handle::new(POINT)).expect("the writer removes the point's label");

    // The reader agrees with the application's readback.
    let mine_points = cogo_points(&doc);
    assert_eq!(mine_points, after_points, "the rebuilt point's fields are the application's");

    // The records the label-off owns: the point entity byte-identical,
    // the database record equal to the application's saved record byte
    // for byte.
    assert_eq!(record_of(&doc, POINT), record_of(&after, POINT), "the point entity carries byte for bit");
    assert_eq!(
        record_of(&doc, DATABASE),
        record_of(&after, DATABASE),
        "the point database record equals the application's saved record byte for byte"
    );

    // The writer changed exactly the database record: every other
    // record carries from the before-stage.
    let mine_md5 = record_md5s(&doc);
    let changed: Vec<u64> = mine_md5
        .iter()
        .filter(|(h, m)| before_md5.get(h).is_some_and(|b| b != *m))
        .map(|(h, _)| *h)
        .collect();
    assert_eq!(changed, [DATABASE], "the writer rewrote exactly the point database record");

    // The handle sets: the only differences are the application save's
    // own churn — the rebuilt drawing keeps the churn objects the save
    // pruned (named), and the save's file carries the churn objects it
    // recreated at new handles (named).
    let (extra, missing) = {
        let a = all_handles(&doc);
        let b = all_handles(&after);
        (a.difference(&b).copied().collect::<Vec<_>>(), b.difference(&a).copied().collect::<Vec<_>>())
    };
    assert_eq!(extra, PRUNED, "the rebuilt drawing keeps exactly the save's pruned churn objects");
    assert_eq!(missing, RECREATED, "the application's file carries exactly its recreated churn objects");

    // The remaining record differences are the save's own: every
    // record that differs between the rebuild and the after-file also
    // differs between the before-stage and the after-file (the save's
    // re-encoded styles/settings).
    let after_md5 = record_md5s(&after);
    for (h, m) in &mine_md5 {
        // Identical, or one of the churn objects the save pruned (mine
        // alone, asserted above; the save's files don't carry them).
        if after_md5.get(h) == Some(m) || PRUNED.contains(h) {
            continue;
        }
        assert!(
            before_md5.get(h).is_some_and(|b| *b != after_md5[h]),
            "record {h:X} differs from the after-file but the save's churn does not explain it"
        );
    }

    // The model-space AECC census: equal to the application's file's.
    let (mine_census, mine_count) = census(&doc);
    let (after_census, after_count) = census(&after);
    assert_eq!(mine_census, after_census, "the model-space AECC census is the application's");
    assert_eq!(mine_count, after_count, "the model-space count is the application's");

    // The round trip: the rebuilt drawing written to the work dir and
    // read back keeps the label-off.
    let rt_path = work.join(format!("p68_labeloff_rt_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&rt_path, &doc).expect("the round trip writes");
    let back = open(&rt_path);
    std::fs::remove_file(&rt_path).unwrap();
    assert_eq!(cogo_points(&back), after_points, "the round trip keeps the rebuilt point fields");
    assert_eq!(record_of(&back, DATABASE), record_of(&after, DATABASE), "the round trip keeps the database record");
    assert_eq!(record_of(&back, POINT), record_of(&after, POINT), "the round trip keeps the point entity's record");
}
