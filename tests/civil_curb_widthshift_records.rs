//! The width-shift curb-return records (the 2026-11-30 wall-tear harvest):
//! when `ACADRUST_CURB_WIDTHSHIFT_DIR` points at a folder holding
//! `curb_W1.dwg` and `curb_W2.dwg` — the Civil 3D drawings the harvest
//! captured (W1 default: entering offsets 3.500, curb-return radius 10; W2
//! widened: entering offsets 10.000, radius 15; see the harvest runlog,
//! artifacts 2026-11-30T22-4x_curb_widthshift — user-drawing provenance, so
//! they are not shipped as fixtures) — this decodes the stored quadrant
//! records and asserts the N-variant map they proved:
//!
//! - the plan form is invariant [FixedLine 10.0, FreeArc{R}, FixedLine],
//!   the arc the quarter circle of the perpendicular roads;
//! - the width shift is local to the entering alignment's quadrant (the
//!   other quadrant's records carry none of it);
//! - every quadrant profile decodes: the widened quadrant's re-solves
//!   from [Tangent, Tangent, Parabola] to [Tangent, Tangent, Parabola,
//!   Tangent], the unwidened one stays all tangents;
//! - each quadrant profile ends at its alignment's plan length (the
//!   harvest's totals).
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{AlignmentElementKind, AlignmentType, ProfilePiece};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

/// What one drawing's quadrant records decoded to.
struct Quadrants {
    /// (name, element kinds, arc radii) per quadrant curb return.
    returns: Vec<(String, Vec<&'static str>, Vec<f64>)>,
    /// (name, piece kinds, the pieces' curve lengths, last PVI station)
    /// per quadrant profile.
    profiles: Vec<(String, Vec<ProfilePiece>, Vec<f64>, f64)>,
}

fn decode(path: &std::path::Path) -> Quadrants {
    let doc = DwgReader::from_file(path).unwrap().read().unwrap();
    let mut q = Quadrants { returns: Vec::new(), profiles: Vec::new() };
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                if a.dxf_name == "AECC_ALIGNMENT" && a.alignment_type() == Some(AlignmentType::CurbReturn) && a.alignment_name().is_some_and(|n| n.contains("Quadrant")) {
                    let elements = a.alignment_elements().unwrap_or_default();
                    let kinds = elements.iter().map(|e| match &e.kind {
                        AlignmentElementKind::FixedLine { .. } => "line",
                        AlignmentElementKind::FreeArc { .. } => "arc",
                        _ => "other",
                    }).collect();
                    let radii = elements.iter().filter_map(|e| match &e.kind { AlignmentElementKind::FreeArc { radius } => Some(*radius), _ => None }).collect();
                    q.returns.push((a.alignment_name().unwrap(), kinds, radii));
                }
                if a.dxf_name == "AECC_PROFILE" && a.profile_name().is_some_and(|n| n.contains("Quadrant")) {
                    let pieces = a.profile_pieces();
                    let pvis = a.profile_pvis();
                    let lengths = pvis.iter().map(|p| p.curve_length).filter(|c| *c != 0.0).collect();
                    q.profiles.push((a.profile_name().unwrap(), pieces.iter().map(|(k, _)| *k).collect(), lengths, pvis.last().map(|p| p.point.x).unwrap_or(f64::NAN)));
                }
            }
        }
    }
    q
}

fn check(dir: &std::path::Path, file: &str, wide_radius: f64, wide_pieces: &[ProfilePiece], wide_curve: f64, wide_total: f64) {
    let q = decode(&dir.join(file));
    // The two quadrant curb returns: the invariant plan form, one arc per
    // return, and the radii the width rule names (the widened quadrant's,
    // the unwidened 10).
    assert_eq!(q.returns.len(), 2, "{:?}", q.returns.iter().map(|r| r.0.clone()).collect::<Vec<_>>());
    let (wide, base) = {
        let i = q.returns.iter().position(|r| r.2.contains(&wide_radius)).unwrap();
        let j = 1 - i;
        (&q.returns[i], &q.returns[j])
    };
    for r in [wide, base] {
        assert_eq!(r.1, ["line", "arc", "line"], "{}", r.0);
    }
    assert_eq!(base.2, [10.0]);
    // The quadrant profiles: the widened quadrant's re-solve, the
    // unwidened quadrant's all-tangent base form.
    assert_eq!(q.profiles.len(), 2, "{:?}", q.profiles.iter().map(|p| p.0.clone()).collect::<Vec<_>>());
    let pw = q.profiles.iter().find(|p| p.0.contains("NE - Quadrant")).unwrap();
    let pb = q.profiles.iter().find(|p| p.0.contains("SE - Quadrant")).unwrap();
    assert_eq!(pw.1, wide_pieces, "{}", pw.0);
    assert_eq!(pb.1, [ProfilePiece::Tangent, ProfilePiece::Tangent, ProfilePiece::Tangent], "{}", pb.0);
    // The exit parabola's curve length and the profile's end station, bit
    // for bit the harvest's decoded records.
    assert!(pw.2.iter().any(|c| c.to_bits() == wide_curve.to_bits()), "{:?}", pw.2);
    assert!(pb.2.is_empty(), "{:?}", pb.2);
    assert_eq!(pw.3.to_bits(), wide_total.to_bits(), "{} vs {wide_total}", pw.3);
    // The unwidened quadrant's profile ends on the base form's plan
    // length: the width shift is local to the widened quadrant.
    assert!((pb.3 - 35.70788944020226).abs() < 1e-9, "{}", pb.3);
}

#[test]
fn curb_widthshift_records_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_CURB_WIDTHSHIFT_DIR").map(std::path::PathBuf::from) else {
        eprintln!("skipped: set ACADRUST_CURB_WIDTHSHIFT_DIR to the folder with curb_W1.dwg and curb_W2.dwg");
        return;
    };
    // W1 (default: offsets 3.500, radius 10): the base profile of three
    // pieces, the exit parabola of the harvest's curve length, the plan
    // total 35.70796326804252.
    check(&dir, "curb_W1.dwg", 10.0, &[ProfilePiece::Tangent, ProfilePiece::Tangent, ProfilePiece::Parabola], 9.999999999985526, 35.70796326804252);
    // W2 (widened: offsets 10.000, radius 15): the re-solved profile of
    // four pieces, plan total 43.56194490206248.
    check(&dir, "curb_W2.dwg", 15.0, &[ProfilePiece::Tangent, ProfilePiece::Tangent, ProfilePiece::Parabola, ProfilePiece::Tangent], 5.1707119872490495, 43.56194490206248);
}
