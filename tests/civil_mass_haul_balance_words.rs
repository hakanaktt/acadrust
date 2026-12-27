//! The mass-haul balance words against the 2026-12-08 capture pair
//! (env-gated; skipped unless `MHBAL_ORACLE_DIR` names a directory holding
//! the pair `mhl_view1_copy.dwg` / `mhl_view2_copy.dwg` — a wizard mass haul
//! diagram's drawing and the same drawing after one balance point moved in
//! the Mass Haul Balancing editor, both saved by the application).
//!
//! The recorded facts under test (docs/civil-write.md §3q"): the balance
//! move writes nothing into the view record; the line's stored curve reads
//! back only before the move (the balancing save's head stamp breaks the
//! reader's framing); and the rebalanced display curve the save stores is
//! [`balance_display_curve`] over the stored curve — reproduced here over
//! the full captured 132-point curve.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::create::{balance_display_curve, curve_interpolation};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;

/// The captured balance-point move (the application's own edit).
const BALANCE_STATION: f64 = 861.325384941292;
const BALANCE_ADJUSTMENT: f64 = 27000.0;
const LINE: u64 = 0x664E;
const VIEW: u64 = 0x664F;

fn oracle_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("MHBAL_ORACLE_DIR").map(std::path::PathBuf::from)
}

fn oracle(dir: &std::path::Path, name: &str) -> acadrust::CadDocument {
    DwgReader::from_file(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .read()
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn arch(doc: &acadrust::CadDocument, handle: u64) -> &ExtendedEntityData {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => &x.data,
        other => panic!("handle {handle:#x} not found: {other:?}"),
    }
}

fn aec_data(doc: &acadrust::CadDocument, handle: u64) -> &acadrust::classes::ToolsetEntity {
    match arch(doc, handle) {
        ExtendedEntityData::Civil(a) => a,
        other => panic!("handle {handle:#x} is not an arch entity: {other:?}"),
    }
}

fn stored_curve(doc: &acadrust::CadDocument) -> Vec<(f64, f64)> {
    aec_data(doc, LINE)
        .mass_haul_points()
        .iter()
        .map(|p| (p.x, p.y))
        .collect()
}

#[test]
fn the_balance_move_writes_nothing_into_the_view_record() {
    let Some(dir) = oracle_dir() else { return };
    let v1 = oracle(&dir, "mhl_view1_copy.dwg");
    let v2 = oracle(&dir, "mhl_view2_copy.dwg");
    assert_eq!(
        aec_data(&v1, VIEW).raw_dwg_data,
        aec_data(&v2, VIEW).raw_dwg_data
    );
}

#[test]
fn the_stored_curve_reads_before_the_move_and_not_after() {
    let Some(dir) = oracle_dir() else { return };
    let v1 = oracle(&dir, "mhl_view1_copy.dwg");
    let v2 = oracle(&dir, "mhl_view2_copy.dwg");
    let before = stored_curve(&v1);
    assert_eq!(before.len(), 132, "the stored curve before the move");
    // The move's station sits strictly inside the stored curve's stations.
    assert!(before.iter().any(|p| p.0 < BALANCE_STATION));
    assert!(before.iter().any(|p| p.0 > BALANCE_STATION));
    assert!(!before
        .iter()
        .any(|p| p.0.to_bits() == BALANCE_STATION.to_bits()));
    // After the move the stored curve list is unchanged, but the save's
    // head stamp shifts the framing and the reader decodes 0 points.
    assert_eq!(stored_curve(&v2).len(), 0, "the rebalanced record's decode");
}

#[test]
fn the_display_curve_derivation_reproduces_the_captured_record() {
    let Some(dir) = oracle_dir() else { return };
    let v1 = oracle(&dir, "mhl_view1_copy.dwg");
    let curve = stored_curve(&v1);
    let display = balance_display_curve(&curve, BALANCE_STATION, BALANCE_ADJUSTMENT).unwrap();
    // Two points inserted at the balance station: the stored segment's
    // interpolation, then that plus the adjustment.
    assert_eq!(display.len(), 134);
    let (left, right) = (curve[67], curve[68]);
    let ordinate =
        curve_interpolation((left.0, left.1), (right.0, right.1), BALANCE_STATION).unwrap();
    assert_eq!(display[68], (BALANCE_STATION, ordinate));
    assert_eq!(display[69].0.to_bits(), BALANCE_STATION.to_bits());
    assert_eq!(display[69].1.to_bits(), (ordinate + BALANCE_ADJUSTMENT).to_bits());
    // The points left of the station are the stored curve verbatim; the
    // points right of it are the stored volumes plus the exact f64 add.
    for (d, s) in display.iter().zip(curve.iter()).take(68) {
        assert_eq!(d, s);
    }
    for (d, s) in display[70..].iter().zip(&curve[68..]) {
        assert_eq!(d.0, s.0);
        assert_eq!(d.1.to_bits(), (s.1 + BALANCE_ADJUSTMENT).to_bits());
    }
    assert_eq!(display[133].0, curve[131].0);
}
