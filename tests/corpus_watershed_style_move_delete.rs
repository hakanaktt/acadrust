//! Watershed-label-style move and delete fixed-point proofs.
//!
//! The reference moves to another existing style first, then the style deletes:
//!
//! * the pre-op stage `wshd_m_1` holds the reference at the "Border &
//!   Contours" surface style (`0x174`) → "Watershed B2" (`0x1BE9`); the
//!   collection lists "Watershed B1" (`0x1BE7`) and "Watershed B2";
//! * `wshd_m_mkstyle` adds "Watershed L2" (`0x1C32`) — the second style the
//!   move needs (the application refuses `LabelStyleId = ObjectId.Null`);
//! * the application's move (`wshd_m_move`) is what the crate's
//!   `set_surface_watershed_label_style` writes on the mkstyle stage: the
//!   surface style's record carries bit for bit with only the reference
//!   slot moved, every civil record as either stage carries it;
//! * the application's delete (`wshd_m_erase`) is what the crate's
//!   `remove_label_style` writes on the move stage: the same records gone
//!   (`0x1BE9` and the component it owns), the collection's record bit for
//!   bit the application's, nothing else touched, and the written file
//!   re-opens as the application's stage;
//! * while the surface style holds the reference, `remove_label_style`
//!   refuses with the application's in-use error, naming the holding record;
//!   after the move it succeeds.
//!
//! The comparison is decoded records, not file bytes: the field bits, typed
//! references and strings of a record's class body. The handle section's byte
//! encoding is this crate's own form, as in every civil writer here. The
//! application's per-save churn is two app-machinery XRecords
//! (`AECC_LASTSAVED_APPVERSION`, `_CurrQry`) recreated and re-keyed at every
//! save; they are non-civil objects, pinned by name and excluded from the
//! civil sweep.
//!
//! These tests are ignored by default. When run explicitly,
//! `WATERSHED_STYLE_FIXTURE_DIR` must name the folder containing the four
//! neutrally named stages; missing input is an error, never a passing proof.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{remove_label_style, set_surface_watershed_label_style};
use acadrust::classes::ToolsetObject;
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter};

/// "Border & Contours" — the surface style the surface `EG` uses; its
/// watershed label-style reference is stable across every stage.
const SURF_STYLE: u64 = 0x174;
/// "Watershed B1" — the other style the drawing already carries.
const B1: u64 = 0x1BE7;
/// "Watershed B2" — the target style. Stable across every stage.
const B2: u64 = 0x1BE9;
/// "Watershed L2" — the style the fixture created for the move. The
/// application's saves keep its handle stable (`0x1C32` in every stage).
const L2: u64 = 0x1C32;
/// The application's per-save churn XRecords (recreated and re-keyed at
/// every save; see the module comment).
const CHURN_XRECORDS: [&str; 2] = ["AECC_LASTSAVED_APPVERSION", "_CurrQry"];

fn fixture_dir() -> std::path::PathBuf {
    std::env::var_os("WATERSHED_STYLE_FIXTURE_DIR")
        .map(std::path::PathBuf::from)
        .expect("WATERSHED_STYLE_FIXTURE_DIR must name the fixture directory when this ignored test is run explicitly")
}

fn open(dir: &std::path::Path, name: &str) -> CadDocument {
    DwgReader::from_file(dir.join(format!("{name}.dwg")))
        .expect("stage file opens")
        .read()
        .expect("stage file parses")
}

/// The object record at `handle` (the stages keep the application's stable
/// handle space; every reference below is a stage handle).
fn at(doc: &CadDocument, handle: u64) -> ToolsetObject {
    match doc.objects.get(&Handle::new(handle)) {
        Some(ObjectType::Civil(a)) => a.clone(),
        other => panic!("no civil object at {handle:x} (got {other:?})"),
    }
}

fn name_of(doc: &CadDocument, handle: u64) -> String {
    at(doc, handle).label_style_name().unwrap_or_default()
}

/// A record's carried form: the field bits of its class body, its typed
/// references, its strings (the decoded-record comparison).
fn record(a: &ToolsetObject) -> (Vec<bool>, Vec<(u64, u8)>, Vec<String>) {
    let (data, start, end) = a.main_stream().expect("the record's main stream");
    let bits = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    (bits, a.typed_handles(), a.decode().strings)
}

fn same_record(x: &CadDocument, y: &CadDocument, k: u64) -> bool {
    match (x.objects.get(&Handle::new(k)), y.objects.get(&Handle::new(k))) {
        (Some(ObjectType::Civil(a)), Some(ObjectType::Civil(b))) => record(a) == record(b),
        (p, q) => p == q,
    }
}

/// The handles of the civil records (the app-machinery XRecords excluded;
/// they churn per save and are pinned separately).
fn civil_handles(doc: &CadDocument) -> Vec<u64> {
    let mut v: Vec<u64> = doc
        .objects
        .iter()
        .filter(|(_, o)| matches!(o, ObjectType::Civil(_)))
        .map(|(h, _)| h.value())
        .collect();
    v.sort();
    v
}

fn entity_handles(doc: &CadDocument) -> Vec<u64> {
    let mut v: Vec<u64> = doc.entities().map(|e| e.as_entity().handle().value()).collect();
    v.sort();
    v
}

/// Both sides carry exactly the two app-machinery XRecords, by name, as
/// non-civil objects.
fn pin_churn(doc: &CadDocument, side: &str) {
    let mut names: Vec<(u64, &str)> = doc
        .objects
        .iter()
        .filter_map(|(h, o)| match o {
            ObjectType::XRecord(x) => Some((h.value(), x.name.as_str())),
            _ => None,
        })
        .collect();
    names.sort_unstable();
    for want in CHURN_XRECORDS {
        assert!(
            names.iter().any(|(_, n)| *n == want),
            "{side}: the per-save XRecord {want} is present"
        );
    }
}

/// (a) The application's move is what the writer writes: on the mkstyle
/// stage, `set_surface_watershed_label_style` to `0x1C32` produces the
/// move stage's surface-style record and touches nothing else.
#[test]
#[ignore = "requires external watershed-style fixtures"]
fn application_move_matches_writer() {
    let dir = fixture_dir();
    let base = open(&dir, "wshd_m_mkstyle");
    let app = open(&dir, "wshd_m_move");
    // The fixture reads before the move.
    assert_eq!(at(&base, SURF_STYLE).surface_watershed_label_style(), Some(Some(B2)),
        "mkstyle stage: Border & Contours still holds Watershed B2");
    assert_eq!(name_of(&base, B2), "Watershed B2");
    assert_eq!(name_of(&base, B1), "Watershed B1");
    assert_eq!(name_of(&base, L2), "Watershed L2", "mkstyle created the move target");
    assert_eq!(at(&app, SURF_STYLE).surface_watershed_label_style(), Some(Some(L2)),
        "move stage: the application moved the reference to Watershed L2");
    assert_eq!(name_of(&app, L2), "Watershed L2");
    assert_eq!(name_of(&app, B2), "Watershed B2", "the move stage still holds Watershed B2");
    // The move, in place, from the same starting document.
    let mut doc = base.clone();
    set_surface_watershed_label_style(&mut doc, Handle::new(SURF_STYLE), Handle::new(L2))
        .expect("the move writes");
    let mine = at(&doc, SURF_STYLE);
    assert_eq!(mine.surface_watershed_label_style(), Some(Some(L2)), "the writer moved the reference");
    // The record is the application's, carried bit for bit.
    assert_eq!(record(&mine), record(&at(&app, SURF_STYLE)),
        "the surface style's record (bits, references, strings) is the application's");
    // Nothing else changed beyond the two saves' own deltas.
    assert_eq!(entity_handles(&doc), entity_handles(&app), "the entity census is the application's");
    assert_eq!(entity_handles(&doc), entity_handles(&base), "the move touches no entity");
    assert_eq!(civil_handles(&doc), civil_handles(&base), "the move takes no record");
    assert_eq!(civil_handles(&app), civil_handles(&base), "the application's move takes no civil record");
    pin_churn(&doc, "mine");
    pin_churn(&app, "application");
    let mut changed = Vec::new();
    for k in civil_handles(&doc) {
        if !same_record(&doc, &app, k) && !same_record(&doc, &base, k) {
            changed.push(k);
        }
    }
    assert!(changed.is_empty(), "civil records changed beyond the move: {changed:x?}");
    println!("move: 0x{SURF_STYLE:x} 0x{B2:x}->0x{L2:x}; surface-style record bit for bit the application's; civil census equal");
}

/// (c) The application's delete is what the writer writes: on the move
/// stage, `remove_label_style` of "Watershed B2" takes the application's
/// records, rewrites the collection's record bit for bit, and the written
/// file re-opens as the application's erase stage.
#[test]
#[ignore = "requires external watershed-style fixtures"]
fn application_delete_matches_writer() {
    let dir = fixture_dir();
    let base = open(&dir, "wshd_m_move");
    let app = open(&dir, "wshd_m_erase");
    assert_eq!(at(&base, SURF_STYLE).surface_watershed_label_style(), Some(Some(L2)),
        "move stage: the reference is on Watershed L2 — B2 is free");
    assert_eq!(at(&app, SURF_STYLE).surface_watershed_label_style(), Some(Some(L2)),
        "erase stage: the reference survives the delete on Watershed L2");
    let owner = at(&base, B2).owner;
    // The delete, in place, from the application's own move stage.
    let mut doc = base.clone();
    remove_label_style(&mut doc, Handle::new(B2)).expect("the delete writes");
    assert_eq!(civil_handles(&doc), civil_handles(&app),
        "the same civil records gone (B2 and the component record it owns)");
    for gone in [B2, B2 + 1] {
        assert!(!doc.objects.contains_key(&Handle::new(gone)), "{gone:x} gone from the writer's result");
        assert!(!app.objects.contains_key(&Handle::new(gone)), "{gone:x} gone from the application's stage");
    }
    // The collection's record is bit for bit the application's.
    assert_eq!(record(&at(&doc, owner.value())), record(&at(&app, owner.value())),
        "the collection record (bits, references, strings) is the application's");
    // No other civil record changed beyond the two saves' own deltas.
    pin_churn(&doc, "mine");
    pin_churn(&app, "application");
    let mut changed = Vec::new();
    for k in civil_handles(&doc) {
        if !same_record(&doc, &app, k) && !same_record(&doc, &base, k) {
            changed.push(k);
        }
    }
    assert!(changed.is_empty(), "civil records changed beyond the delete: {changed:x?}");
    assert_eq!(entity_handles(&doc), entity_handles(&app), "the entity census is the application's");
    // The written file re-opens as the application's erase stage.
    let path = std::env::temp_dir().join(format!("watershed-style-erase-{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &doc).expect("the document writes");
    let back = DwgReader::from_file(&path).expect("the round trip reopens").read().expect("the round trip parses");
    std::fs::remove_file(&path).expect("the temp removed");
    assert_eq!(civil_handles(&back), civil_handles(&app), "the round trip: the same records gone");
    assert_eq!(at(&back, SURF_STYLE).surface_watershed_label_style(), Some(Some(L2)),
        "the round trip keeps the reference on Watershed L2");
    assert_eq!(name_of(&back, L2), "Watershed L2", "the referenced style survives with its name");
    println!("delete: B2 0x{B2:x} (+ its component) gone as the application's; collection 0x{:x} bit for bit; round trip reads L2", owner.value());
}

/// (b) While the surface style holds the reference, the delete refuses with
/// the application's own in-use error, naming the holding record and leaving
/// the drawing as it was; the move frees the style and the delete then succeeds.
#[test]
#[ignore = "requires external watershed-style fixtures"]
fn the_delete_refuses_until_the_reference_moves() {
    let dir = fixture_dir();
    let mut doc = open(&dir, "wshd_m_mkstyle");
    assert_eq!(at(&doc, SURF_STYLE).surface_watershed_label_style(), Some(Some(B2)),
        "mkstyle stage: Border & Contours holds Watershed B2");
    let before = civil_handles(&doc);
    let err = remove_label_style(&mut doc, Handle::new(B2)).expect_err("the in-use delete refuses");
    let msg = err.to_string();
    assert!(msg.contains("AECC_SURFACE_STYLE"),
        "the refusal names the holding record: {msg}");
    assert_eq!(civil_handles(&doc), before, "the refusal left the records as they were");
    assert_eq!(at(&doc, SURF_STYLE).surface_watershed_label_style(), Some(Some(B2)),
        "the refusal left the reference as it was");
    assert_eq!(name_of(&doc, B2), "Watershed B2", "the refused style stays");
    // The reference moves (the application's accepted route), then the
    // delete succeeds.
    set_surface_watershed_label_style(&mut doc, Handle::new(SURF_STYLE), Handle::new(L2))
        .expect("the move writes");
    remove_label_style(&mut doc, Handle::new(B2)).expect("after the move the delete writes");
    assert!(!doc.objects.contains_key(&Handle::new(B2)), "B2's record is gone");
    assert_eq!(at(&doc, SURF_STYLE).surface_watershed_label_style(), Some(Some(L2)),
        "the reference stays on Watershed L2");
    assert_eq!(name_of(&doc, L2), "Watershed L2");
    println!("refusal while held (AECC_SURFACE_STYLE named), move frees, delete then succeeds");
}
