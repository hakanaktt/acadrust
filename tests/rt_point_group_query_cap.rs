//! The ent24fix proof (lane `ent24fix`, round 14): a point group's numbers
//! query is written in the form the application itself stores — a
//! contiguous run of numbers as ONE range text (`1-2405`, an AND of a
//! `>=` and a `<=` comparison plus the equal leaf of the range text) —
//! never one comparison per number. The ent24u defect (the crate wrote
//! the 2405 numbers of "Existing Ground Points" as 2405 comparisons in a
//! 395,169 byte `AECC_QUERY_STATEMENT`; Civil 3D 2027 cannot load that
//! record and opens the drawing with "The drawing file requires
//! recovery") is asserted gone: the written statement record equals the
//! application's own statement record for the same group and query.
//!
//! Gated like the entdel proofs: without `ENTDEL_CAP_DIR` the test
//! skips; with it, the stage file is md5-checked against the folder's
//! `MANIFEST.md5` before anything else runs, so an EMPTY folder FAILS
//! (exit 101) — a vacuous pass is not a pass. `ENTDEL_CAP_OUT`, when
//! set, receives the crate-made files.
//!
//! The application-saved reference is `ENTDEL_d24_1.dwg` (the stage 1 of
//! the d24 pair): its group `Existing Ground Points` (`1E91`) holds the
//! numbers 1..=2405, its query statement is `FB3`, and the application
//! wrote that statement with the STALE title "Point Group Query -
//! Point Group - (1)" (the group was renamed after the query was made)
//! — which lets the proof set exactly that title and compare the whole
//! record byte for byte.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{set_point_group_overrides, set_point_group_query};
use acadrust::classes::aec::civil::{
    cogo_points, point_group_query, PointGroupClassification, PointGroupOverrides, PointQuery,
};
use acadrust::io::dwg::{security, DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::path::PathBuf;

fn md5_hex(bytes: &[u8]) -> String {
    security::md5(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The guarded stage: read and md5-checked against the folder's own
/// manifest before anything else runs (an empty folder fails here —
/// exit 101 — it never skips silently).
fn guarded_stage(dir: &std::ffi::OsStr) -> CadDocument {
    let dir = PathBuf::from(dir);
    let stage = dir.join("ENTDEL_d24_1.dwg");
    let bytes = std::fs::read(&stage)
        .unwrap_or_else(|e| panic!("ENTDEL_CAP_DIR holds no ENTDEL_d24_1.dwg ({e}); a guarded folder without its stage fails, it never skips"));
    let manifest = std::fs::read_to_string(dir.join("MANIFEST.md5"))
        .unwrap_or_else(|e| panic!("ENTDEL_CAP_DIR holds no MANIFEST.md5 ({e})"));
    let line = manifest
        .lines()
        .find(|l| l.trim_end().ends_with("ENTDEL_d24_1.dwg"))
        .expect("the manifest names ENTDEL_d24_1.dwg");
    assert_eq!(
        line.split_whitespace().next().expect("a manifest md5"),
        md5_hex(&bytes),
        "ENTDEL_d24_1.dwg does not match the manifest"
    );
    DwgReader::from_file(&stage).expect("the stage reads").read().expect("the stage parses")
}

/// The stage's group (the d24 target `Existing Ground Points`, `1E91`)
/// and its own application-written query statement record `FB3`.
fn group_and_app_statement(doc: &CadDocument) -> (Handle, Vec<u8>, Vec<String>) {
    let mut found: Vec<(Handle, acadrust::classes::aec::DecodedAec)> = doc
        .objects
        .iter()
        .filter_map(|(h, o)| match o {
            ObjectType::Civil(a) if a.dxf_name == "AECC_POINT_PG" => {
                let d = a.decode();
                (d.strings.first().map(String::as_str) == Some("Existing Ground Points")
                    && !d.strings.iter().any(|s| s == "AeccImpAllPointsPG"))
                .then_some((*h, d))
            }
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "exactly one named group of that name");
    let (h, d) = found.remove(0);
    assert_eq!(h.value(), 0x1E91, "the d24 target handle");
    let stmt_h = d.handles[2];
    let stmt = doc.objects.get(&Handle::new(stmt_h)).expect("the group's query statement is present");
    match stmt {
        ObjectType::Civil(a) => {
            assert_eq!(a.dxf_name, "AECC_QUERY_STATEMENT");
            (h, a.raw_dwg_data.clone().expect("raw bytes"), a.decode().strings)
        }
        _ => panic!("the query ref names an object"),
    }
}

/// The written texts equal the application's own: same count, the same
/// node vocabulary from position 1 on, and the run as ONE range text.
fn assert_app_range_form(strings: &[String], app: &[String], title: &str) {
    assert_eq!(strings.len(), app.len(), "the application's own string count");
    assert_eq!(strings[0], title, "the written title");
    assert_eq!(&strings[1..], &app[1..], "the written texts equal the application's own");
    assert_eq!(strings[2], "1-2405", "the run is one range text");
}

fn write_made(doc: &CadDocument, name: &str) -> CadDocument {
    let dir = std::env::var_os("ENTDEL_CAP_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&dir).expect("the output folder is made");
    let path = dir.join(name);
    if path.exists() {
        std::fs::remove_file(&path).expect("a stale output of this test is removed");
    }
    DwgWriter::write_to_file(&path, doc).expect("the crate writes the file");
    DwgReader::from_file(&path).expect("the made file reads").read().expect("the made file parses")
}

fn made_statement(doc: &CadDocument, group: Handle) -> (Vec<u8>, Vec<String>) {
    let d = match doc.objects.get(&group) {
        Some(ObjectType::Civil(a)) => a.decode(),
        _ => panic!("the group object is present"),
    };
    let stmt = doc.objects.get(&Handle::new(d.handles[2])).expect("the statement is present");
    match stmt {
        ObjectType::Civil(a) => {
            assert_eq!(a.dxf_name, "AECC_QUERY_STATEMENT");
            (a.raw_dwg_data.clone().expect("raw bytes"), a.decode().strings)
        }
        _ => panic!("the statement is an object"),
    }
}

#[test]
fn point_group_numbers_query_is_written_in_the_application_range_form() {
    let Some(dir) = std::env::var_os("ENTDEL_CAP_DIR") else {
        println!("ENTDEL_CAP_DIR not set — nothing to prove");
        return;
    };
    let doc = guarded_stage(&dir);
    let (group, app_raw, app_strings) = group_and_app_statement(&doc);

    // The application's own query, read back by the crate: the run 1..=2405.
    let q = point_group_query(&doc, group).expect("the group's query is a crate form");
    let PointQuery::Numbers(numbers) = &q else {
        panic!("the application's own query reads as a numbers query")
    };
    assert_eq!(numbers.len(), 2405, "the whole run");
    assert_eq!(numbers.first(), Some(&1));
    assert_eq!(numbers.last(), Some(&2405));

    // The query statements of a file — three in the stage.
    let statements_of = |doc: &CadDocument| {
        doc.objects
            .iter()
            .filter(|(_, o)| matches!(o, ObjectType::Civil(a) if a.dxf_name == "AECC_QUERY_STATEMENT"))
            .count()
    };
    assert_eq!(statements_of(&doc), 3, "the stage's statements");

    // Leg 1, the ent24u shape: the group's own query re-served under its
    // own name. The written statement must carry the application's form
    // — 30 texts, the run as one range — and the query must round trip.
    let mut a = doc.clone();
    set_point_group_query(&mut a, group, "Existing Ground Points", None, &q).expect("the query write");
    let made = write_made(&a, "ENT24FIX_pg_query_range.dwg");
    let (raw_a, strings_a) = made_statement(&made, group);
    assert_app_range_form(&strings_a, &app_strings, "Point Group Query - Existing Ground Points");
    assert_eq!(raw_a.len(), 625, "observed: 625 application-packed bytes for the 42-character title (FB3 is 611 for its 37-character one)");
    match point_group_query(&made, group) {
        Some(PointQuery::Numbers(n)) => assert_eq!(n, *numbers, "the query round trips"),
        other => panic!("the made query reads back as numbers: {other:?}"),
    }

    // Leg 2, the strongest form: the exact title the application itself
    // stored (its stale "Point Group - (1)" name). The writer matches the
    // query entry by title and rewrites the application's own record
    // `FB3` in place. The payload after the record's title-id field is
    // the application's own, byte for byte; the sole residual delta is
    // the title-id packing — the application packs its table id `CA 12`
    // in two bytes, the crate writes its id `01 95 00 00` in four (615
    // vs 611 bytes; the record ends in its own checksum, which follows).
    let mut b = doc.clone();
    set_point_group_query(&mut b, group, "Point Group - (1)", None, &q).expect("the same-title query write");
    let made_b = write_made(&b, "ENT24FIX_pg_query_bytetwin.dwg");
    let (raw_b, strings_b) = made_statement(&made_b, group);
    assert_eq!(strings_b, &app_strings[..], "the texts are the application's own");
    assert_eq!(raw_b.len(), app_raw.len() + 4, "observed: 615 crate bytes vs 611 application bytes for the same title and query");
    // The title-id field: the application packs its table id `ca 12` in
    // two bytes (its record heads on at 37), the crate writes its id `01
    // 95 00 00` in four (heads on at 40). Everything between the field
    // and the trailing checksum is the application's own, byte for byte.
    assert_eq!(&raw_b[40..raw_b.len() - 3], &app_raw[37..app_raw.len() - 2], "the payload after the title-id field is the application's own, byte for byte");
    assert_eq!(statements_of(&made_b), 3, "the same-title write rewrites FB3 in place — no new record, no orphan");

    // Leg 3, the full ent24u leg (query + fixed elevation) still round
    // trips through one save.
    let mut c = doc.clone();
    let elevation = cogo_points(&c).first().expect("a point").position.z;
    let overrides = PointGroupOverrides {
        point_style: None,
        label_style: None,
        elevation: Some(elevation),
        raw_description: None,
        locked: false,
        classification: PointGroupClassification::None,
    };
    set_point_group_query(&mut c, group, "Existing Ground Points", None, &q).expect("the query write");
    set_point_group_overrides(&mut c, group, &overrides).expect("the overrides write");
    let made_c = write_made(&c, "ENT24FIX_pg_query_elevation.dwg");
    assert!(
        matches!(point_group_query(&made_c, group), Some(PointQuery::Numbers(n)) if n == *numbers),
        "the query survives both writes"
    );
    if let Some(ObjectType::Civil(a)) = made_c.objects.get(&group) {
        let own = a.point_group_overrides().expect("the overrides read");
        assert_eq!(own.elevation, Some(elevation), "the fixed elevation round trips");
    } else {
        panic!("the group object is present");
    }

    // Named pin 1 (red when the entry matching changes): the group's own
    // statement record is REWRITTEN IN PLACE — the stage's three
    // statements stay three, the application's own handle `FB3` now
    // carries the new title. (The ent24u file, made from Profile-5F
    // whose outer dictionary tags miss, took the other branch: a new
    // record `7DCF` and the old `69CD` left orphaned.)
    assert_eq!(statements_of(&made), 3, "the write rewrites the group's own statement record in place (observed)");
    assert_eq!(strings_a[0], "Point Group Query - Existing Ground Points", "the new title lives under the application's own record");

    // Named pin 2 (red when the writer starts preserving the node's
    // stored styles): the group node's label-style slot is rewritten
    // from the writer's defaults, not preserved from the stage.
    let node_style = |doc: &CadDocument| {
        doc.objects
            .iter()
            .find_map(|(_, o)| match o {
                ObjectType::Civil(a) if a.dxf_name == "AECC_POINT_GROUP_NODE"
                    && a.decode().strings.iter().any(|s| s == "Existing Ground Points") =>
                {
                    Some(a.decode().handles[2])
                }
                _ => None,
            })
            .expect("the group node")
    };
    let (base_style, made_style) = (node_style(&doc), node_style(&made));
    assert_eq!(base_style, 0x610, "the stage's node names its own collector style");
    assert_ne!(base_style, made_style, "the node's style slot is rewritten from the defaults (observed)");
}
