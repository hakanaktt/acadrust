//! The segment table style boundary (the labelcap1 capture's guarded
//! `LB69_table_1.dwg`, the application's own fresh save of the drawing
//! whose two paired segment tables `0x5658` and `0x565B` carry the row's
//! named difference): CHARACTERIZATION ONLY — no writer change, no
//! staged output. The reader is byte-faithful and this test pins the
//! boundary:
//!
//! * `0x5658` reads `table_style = Some(0x2A2B)` (the drawing's
//!   schedule table style) and `sibling = Some(0x565B)`; the handle
//!   stream's slots carry them.
//! * `0x565B` reads `table_style = None` — its bytes store a null in
//!   the style slot (state `0x27`, members empty, anchor points
//!   present) — while the APPLICATION reports a style for it: the
//!   application's StyleId on `0x565B` is a DERIVATION (from the
//!   paired table's style through the sibling link), not bytes.
//! * Neither record's raw body carries the literal bytes of the style
//!   handle (`2A 2B` / `2B 2A`): the handle stream is offset-coded, so
//!   no byte search can see the style — the reader's `Some(0x2A2B)` on
//!   `0x5658` comes from the decoded stream alone.
//!
//! Closing the row's difference means either mapping the application's
//! derivation into a reader note or changing nothing — the bytes store
//! what the reader reports.
//!
//! The stage file's md5 is verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails
//! against an empty folder. Skipped without `LB69_CAP_DIR`.
#![cfg(feature = "civil")]

use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;
use std::path::PathBuf;

/// The paired tables, the capture's own handles.
const AREA_TABLE: u64 = 0x5658;
const OTHER_TABLE: u64 = 0x565B;
const STAGE: &str = "LB69_table_1.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn arch_data(doc: &acadrust::CadDocument, handle: u64) -> Option<acadrust::classes::ToolsetEntity> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.clone()),
            _ => None,
        },
        _ => None,
    }
}

#[test]
fn the_segment_table_style_boundary_is_as_the_bytes_store_it() {
    let Some(cap) = std::env::var_os("LB69_CAP_DIR").map(PathBuf::from) else {
        eprintln!("LB69_CAP_DIR unset: the segment table style boundary proof is skipped");
        return;
    };

    // The capture's stage, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    let got = md5_hex(&std::fs::read(cap.join(STAGE)).expect("the stage reads"));
    assert!(
        manifest.lines().any(|l| l.ends_with(STAGE) && l.starts_with(&got)),
        "{STAGE}: md5 {got} is not the manifest's"
    );

    let doc = DwgReader::from_file(cap.join(STAGE)).unwrap().read().unwrap();

    // The paired tables read exactly as their bytes store them.
    let area = arch_data(&doc, AREA_TABLE).expect("the area table is in the model");
    let other = arch_data(&doc, OTHER_TABLE).expect("the paired table is in the model");
    let area_table = area.segment_table().expect("the area table decodes");
    let other_table = other.segment_table().expect("the paired table decodes");
    assert_eq!(area_table.state, 0x27, "the area table's state word");
    assert_eq!(area_table.table_style, Some(0x2A2B), "the area table stores the schedule table style");
    assert_eq!(area_table.sibling, Some(OTHER_TABLE), "the area table pairs with 0x{OTHER_TABLE:X}");
    assert_eq!(other_table.state, 0x27, "the paired table's state word");
    assert_eq!(other_table.table_style, None, "the paired table's bytes store a null style");
    assert_eq!(other_table.sibling, Some(AREA_TABLE), "the paired table pairs back");
    assert!(other_table.members.is_empty(), "the paired table lists no member rows");
    assert!(area.segment_table_anchor_points().is_some(), "the area table carries its anchor points");
    assert!(other.segment_table_anchor_points().is_some(), "the paired table carries its anchor points");

    // THE BOUNDARY: the literal bytes of the style handle occur in
    // neither raw — the handle stream is offset-coded, and the
    // application's StyleId on the null-storing table is a derivation
    // the bytes do not carry.
    for (name, a) in [("0x5658", &area), ("0x565B", &other)] {
        let raw = a.raw_dwg_data.as_deref().expect("the record's raw");
        assert!(
            !raw.windows(2).any(|w| w == [0x2A, 0x2B]) && !raw.windows(2).any(|w| w == [0x2B, 0x2A]),
            "{name}: the style handle's literal bytes do not occur in the raw"
        );
    }
}
