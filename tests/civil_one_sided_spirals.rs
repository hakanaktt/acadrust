//! Free spiral-curve-spirals with a spiral on one side only, as Civil 3D
//! 2027 writes them: when `ACADRUST_CIVIL3D_SPIRALS_DIR` points at a folder
//! holding `c3d-shapes.dwg` — made headless by Civil 3D 2027's own
//! `AddFreeSCS` between two fixed lines (made-up alignments near E 500000,
//! N 6900000: lines of 300 turning 0.5 rad, radius 300), each shape with
//! spirals of 60 and 40, and clothoid and Bloss curves with a zero length
//! on one side (the alignments named R1-18 to R1-21 in that drawing) — this decodes the one-sided records:
//! constraint 0xA0002 with the spiral in's length and the radius, 0xA0006
//! with the radius and the spiral out's length.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{AlignmentElementKind, AlignmentPiece, SpiralShape};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

#[test]
fn civil_3ds_one_sided_curves_read_as_themselves() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL3D_SPIRALS_DIR") else { return };
    let path = std::path::Path::new(&dir).join("c3d-shapes.dwg");
    if !path.exists() {
        return;
    }
    let doc = DwgReader::from_file(&path).unwrap().read().unwrap();
    // Name, the curve's spirals and shape, and the length Civil 3D gives
    // the alignment.
    let expected = [
        ("R1-1-Clothoid-60-40", 60.0, 40.0, SpiralShape::Clothoid, 596.6234480709925),
        ("R1-4-Bloss-60-40", 60.0, 40.0, SpiralShape::Bloss, 596.6903927590945),
        ("R1-18-Clothoid-60-0", 60.0, 0.0, SpiralShape::Clothoid, 596.677219116575),
        ("R1-19-Clothoid-0-40", 0.0, 40.0, SpiralShape::Clothoid, 596.7410762217521),
        ("R1-20-Bloss-60-0", 60.0, 0.0, SpiralShape::Bloss, 596.7230239263179),
        ("R1-21-Bloss-0-40", 0.0, 40.0, SpiralShape::Bloss, 596.7622161001105),
    ];
    let mut found = 0;
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        let Some(name) = a.alignment_name() else { continue };
        let Some(&(_, spiral_in, spiral_out, shape, length)) = expected.iter().find(|c| c.0 == name) else { continue };
        found += 1;
        let kinds: Vec<AlignmentElementKind> = a.alignment_elements().unwrap().into_iter().map(|e| e.kind).collect();
        assert!(kinds.contains(&AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, radius: 300.0, spiral_out, shape }), "{name}: {kinds:?}");
        let pieces = a.alignment_pieces_with_curvature();
        let spirals = pieces.iter().filter(|p| p.0 == AlignmentPiece::Spiral).count();
        assert_eq!(spirals, usize::from(spiral_in > 0.0) + usize::from(spiral_out > 0.0), "{name}");
        // The end of the geometry points: the lines, the arc and the
        // spirals (measured along their solved points, within the 1 m
        // chords' few hundredths of a millimetre).
        let end = a.alignment_geometry_points().last().unwrap().distance;
        assert!((end - length).abs() < 1e-4, "{name}: {end} should be {length}");
    }
    assert_eq!(found, expected.len());
}
