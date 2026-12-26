//! Codec-only roundtrip tests for the alignment cluster (docs/civil-write.md
//! §3a, §3e): every test writes with the `create` writers, saves the DWG to a
//! scratch file, reopens it with `DwgReader::from_file` and asserts the
//! documented fields on the decoded records.
//!
//! Boundaries (per the write-surface audit):
//! - offset alignments: transitions follow their parent over arcs as the
//!   application stores them (sampled at the arc midpoints and element
//!   boundaries); the application's shared transitions between chained
//!   widenings are written;
//! - curb returns: one-arc, three-arc and clothoid spiral-curve-spiral
//!   groups (spiral-spiral groups and 0/1 overlaps are refused, not tested);
//! - surface profiles: the chainless form carries no elevations (the
//!   application samples the surface), so their asserts are structural
//!   only; the sampled chain is written by `add_surface_profile_with_chain`
//!   (tests/civil_write_surface_profile_chains.rs).
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetEntity;
use acadrust::classes::aec::civil::{
    add_alignment, add_alignment_of_kind, add_alignment_with_best_fit_regression, add_alignment_with_curves, add_curb_return, add_curb_return_with, add_curb_return_with_profile, add_design_speeds, add_offset_alignment, add_offset_alignment_with_widenings, add_offset_profile, add_profile, add_profile_entities, add_profile_with_curves, add_station_equations, add_surface_profile, add_tin_surface, ensure_civil, display_station, AlignmentElement, AlignmentElementKind, AlignmentKind, BestFitPoint, BestFitRegression, AlignmentPiece, AlignmentType, CurbReturnCurve, CurbReturnProfile, DesignSpeed, ProfileEntity, ProfilePiece, StationEquation, VertexCurve, VerticalCurve, Widening,
};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::{DxfVersion, Handle, Vector2};
use acadrust::CadDocument;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The codec builds no surfaces: the tests' engine (see `support/surface_engine.rs`).
mod engine_support {
    pub use acadrust::classes::aec::civil::{GridNodes, MergeKeep, Overlay, SurfaceEngine, TinBoundaryType, TinCrossingElevation, TinDefinition, TinOperation, Triangulation};
    pub use acadrust::types::{Vector2, Vector3};
    pub mod engine {
        use super::*;
        include!("support/surface_engine.rs");
    }
}

fn surface_engine() {
    acadrust::classes::aec::civil::set_surface_engine(&engine_support::engine::TEST_ENGINE);
}

static SCRATCH: AtomicUsize = AtomicUsize::new(0);

/// A drawing with the civil tree the alignment and profile writers need.
fn drawing() -> CadDocument {
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1032;
    ensure_civil(&mut doc).unwrap();
    doc
}

fn arch(doc: &CadDocument, h: Handle) -> ToolsetEntity {
    match doc.get_entity(h) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.clone(),
            _ => panic!("not an arch entity"),
        },
        _ => panic!("entity missing"),
    }
}

/// Save to a unique scratch file, reopen it, drop the file.
fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
    let n = SCRATCH.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("rt_align_{tag}_{}_{}.dwg", std::process::id(), n));
    DwgWriter::write_to_file(&path, doc).unwrap();
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    std::fs::remove_file(&path).unwrap();
    back
}

/// 1. Alignments: siteless, with curves (arc, spiral-curve-spiral) and of
///    kind (centerline, utility, rail).
#[test]
fn rt_align_siteless_curves_and_kinds_round_trip() {
    surface_engine();
    use AlignmentElementKind::{FixedLine, FreeArc, FreeSpiralCurveSpiral};
    let mut doc = drawing();
    let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0), Vector2::new(300.0, -50.0)];
    let plain = add_alignment(&mut doc, "AL0", &v, None).unwrap();
    let arc_r = 169.4427190999918;
    let scs = VertexCurve::SpiralCurveSpiral { spiral_in: 20.0, radius: 50.0, spiral_out: 20.0 };
    let curved = add_alignment_with_curves(&mut doc, "AL1", &v, &[VertexCurve::Arc(arc_r), scs], None).unwrap();
    let center = add_alignment_of_kind(&mut doc, "ALC", &v[..2], &[], AlignmentKind::Centerline, None).unwrap();
    let utility = add_alignment_of_kind(&mut doc, "ALU", &v[..2], &[], AlignmentKind::Utility, None).unwrap();
    let rail = add_alignment_of_kind(&mut doc, "ALR", &v[..2], &[], AlignmentKind::Rail { gauge: 1.435 }, None).unwrap();
    let back = roundtrip(&doc, "kinds");

    // Siteless: name, start station, the solved polyline and the stored
    // line elements, all bit-exact.
    let a = arch(&back, plain);
    assert_eq!(a.alignment_name(), Some("AL0".into()));
    assert_eq!(a.alignment_start_station(), Some(0.0));
    assert_eq!(a.alignment_polylines(), vec![v.to_vec()]);
    assert_eq!(a.alignment_type(), Some(AlignmentType::Centerline));
    let elements = a.alignment_elements().unwrap();
    assert_eq!(elements.iter().map(|e| (e.id, e.previous, e.next)).collect::<Vec<_>>(), [(1, 0, 2), (2, 1, 3), (3, 2, 0)]);
    assert_eq!(elements[0].kind, FixedLine { start: v[0], end: v[1] });
    assert_eq!(elements[2].kind, FixedLine { start: v[2], end: v[3] });

    // Curves: the lines keep ids 1..3, the arc takes 4 and the
    // spiral-curve-spiral 5, linked along the path; the solved pieces run
    // line, arc, line, spiral, arc, spiral, line.
    let a = arch(&back, curved);
    let elements = a.alignment_elements().unwrap();
    assert_eq!(elements.iter().map(|e| (e.id, e.previous, e.next)).collect::<Vec<_>>(), [(1, 0, 4), (2, 4, 5), (3, 5, 0), (4, 1, 2), (5, 2, 3)]);
    assert_eq!(elements[3].kind, FreeArc { radius: arc_r });
    assert_eq!(elements[4].kind, FreeSpiralCurveSpiral { spiral_in: 20.0, radius: 50.0, spiral_out: 20.0, shape: acadrust::classes::aec::civil::SpiralShape::Clothoid });
    let pieces = a.alignment_pieces();
    assert_eq!(pieces.iter().map(|p| p.0).collect::<Vec<_>>(), [
        AlignmentPiece::Line,
        AlignmentPiece::Curve,
        AlignmentPiece::Line,
        AlignmentPiece::Spiral,
        AlignmentPiece::Curve,
        AlignmentPiece::Spiral,
        AlignmentPiece::Line
    ]);
    // Geometry points of the line-arc-line-scs-line run.
    let names: Vec<&str> = a.alignment_geometry_points().iter().map(|g| g.name).collect();
    assert_eq!(names, ["BP", "PC", "PT", "TS", "SC", "CS", "ST", "EP"]);

    // Kinds: the record's type word (1 centerline, 4 utility, 5 rail) and
    // the rail gauge read back.
    assert_eq!(arch(&back, center).alignment_type(), Some(AlignmentType::Centerline));
    assert_eq!(arch(&back, utility).alignment_type(), Some(AlignmentType::Miscellaneous));
    let r = arch(&back, rail);
    assert_eq!(r.alignment_type(), Some(AlignmentType::Rail));
    assert_eq!(r.alignment_track_gauge(), Some(1.435));
}

/// 2. Station anchors, design speeds and station equations. A profile adds
///    a start anchor; each speed and equation ties to an anchor of kind 2
///    and 3 by a version-4 GUID.
#[test]
fn rt_align_anchors_speeds_and_equations_round_trip() {
    surface_engine();
    let mut doc = drawing();
    let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0)];
    let a = add_alignment_with_curves(&mut doc, "AL1", &v, &[VertexCurve::Arc(169.4427190999918)], None).unwrap();
    let p = add_profile(&mut doc, a, "P1", &[Vector2::new(0.0, 10.0), Vector2::new(200.0, 12.0)], &[], None).unwrap();
    add_design_speeds(&mut doc, a, &[(60.0, 30.0), (0.0, 50.0)]).unwrap();
    add_station_equations(&mut doc, a, &[(80.0, 1000.0, true)]).unwrap();
    add_station_equations(&mut doc, a, &[(150.0, 2000.0, false)]).unwrap();
    let back = roundtrip(&doc, "timing");

    let r = arch(&back, a);
    // Speeds in station order, equations in raw station order; the station
    // back is what the equations before give at the raw station (80 then
    // 1070 for 1000 ahead from 80).
    assert_eq!(r.alignment_design_speeds(), [DesignSpeed { station: 0.0, speed: 50.0 }, DesignSpeed { station: 60.0, speed: 30.0 }]);
    let equations = r.alignment_station_equations();
    assert_eq!(equations, [
        StationEquation { raw: 80.0, back: 80.0, ahead: 1000.0, increasing: true },
        StationEquation { raw: 150.0, back: 1070.0, ahead: 2000.0, increasing: false },
    ]);
    // Displayed stations between the equations add 1000 ahead.
    assert_eq!(display_station(&equations, 90.0), 1010.0);

    // The anchors: one per speed (kind 2), one per equation (kind 3), and
    // the profile's start anchor (kind 32763).
    let anchors = r.alignment_anchors().unwrap();
    let mut tagged: Vec<(i32, f64)> = anchors.iter().map(|x| (x.kind, x.station)).collect();
    tagged.sort_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)));
    assert_eq!(tagged, [(2, 0.0), (2, 60.0), (3, 80.0), (3, 150.0), (32763, 0.0)]);
    // Every anchor is kept by a distinct identifier (a version-4 GUID as
    // written; the record's byte order is not asserted).
    let mut ids: Vec<[u8; 16]> = anchors.iter().map(|x| x.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), anchors.len());
    // The profile's start anchor sits at station 0 on the first line
    // element (the arc is element 3).
    let start = anchors.iter().find(|x| x.kind == 32763).unwrap();
    assert_eq!((start.element, start.previous, start.next), (1, 0, 3));
    // The first line runs to the arc's tangent point at 60.
    assert_eq!((start.along, start.value), (0.0, 0.0));
    assert!((start.remaining - start.element_start.distance(&start.element_end)).abs() < 1e-12);
    assert!((start.remaining - 60.0).abs() < 1e-9);
    assert!(start.flag);
    assert_eq!((start.element_start, start.point), (v[0], v[0]));
    assert!(start.element_end.distance(&Vector2::new(60.0, 0.0)) < 1e-9);
    // The profile reads back by its name.
    assert_eq!(arch(&back, p).profile_name().as_deref(), Some("P1"));
}

/// 3. Offset alignments, with and without widenings. A transition longer
///    than 0 that crosses parent arcs is stored the application's way:
///    offset-interpolated points at the arc midpoints and the element
///    boundaries it crosses.
#[test]
fn rt_align_offset_and_widenings_round_trip() {
    surface_engine();
    let v = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0)];
    let arc_r = 169.4427190999918;

    // Full-range offsets both sides of a line-arc-line parent.
    let mut doc = drawing();
    let parent = add_alignment_with_curves(&mut doc, "AL1", &v, &[VertexCurve::Arc(arc_r)], None).unwrap();
    let right = add_offset_alignment(&mut doc, parent, "OR", 10.0, None, None).unwrap();
    let left = add_offset_alignment(&mut doc, parent, "OL", -10.0, None, None).unwrap();
    let back = roundtrip(&doc, "offset");
    let region_end = |h: Handle| arch(&back, h).alignment_offset_parameters().unwrap().regions[0].parent_end;
    let parent_end = region_end(right);
    for (h, offset, radius) in [(right, 10.0, arc_r + 10.0), (left, -10.0, arc_r - 10.0)] {
        let o = arch(&back, h);
        assert_eq!(o.alignment_type(), Some(AlignmentType::Offset));
        assert_eq!(o.alignment_offset_parent(), Some(parent.value()));
        let p = o.alignment_offset_parameters().unwrap();
        assert!(p.dynamic && p.left == (offset < 0.0) && p.offset == offset && p.regions.len() == 1);
        let region = &p.regions[0];
        // The writer's computed parent length (the range's end) is the same
        // value in both offsets' regions.
        assert_eq!((region.offset, region.parent_start, region.kind), (offset, 0.0, 2));
        assert_eq!(region.parent_end, parent_end);
        // Elements 2n+1..: the two lines and the concentric arc between
        // them; the map names the parent element each follows.
        assert_eq!(p.element_map, [(1, vec![7]), (2, vec![9]), (3, vec![8])]);
        assert_eq!(region.first_element, 7);
        assert_eq!(region.last_element, 9);
        assert_eq!(o.alignment_start_station(), Some(0.0));
        // The offset alignment's own start anchor (kind 2) carries its
        // design speed of 0.
        assert_eq!(o.alignment_design_speeds(), [DesignSpeed { station: 0.0, speed: 0.0 }]);
        let own = o.alignment_anchors().unwrap();
        assert_eq!(own.len(), 1);
        assert_eq!((own[0].kind, own[0].element, own[0].station), (2, 7, 0.0));
        // The solved run: line, arc, line; the arc concentric with the
        // parent's, its radius the parent's plus the offset on the outside
        // and minus it on the inside.
        let pieces = o.alignment_pieces_with_curvature();
        assert_eq!(pieces.iter().map(|p| p.0).collect::<Vec<_>>(), [AlignmentPiece::Line, AlignmentPiece::Curve, AlignmentPiece::Line]);
        let curvature = pieces[1].1;
        assert!((curvature * radius - 1.0).abs() < 1e-9, "radius {radius} vs curvature {curvature}");
    }
    // The parent holds an anchor (kind 6) at each end of each range, on
    // the element the station lies on: the first and last line here.
    let anchors = arch(&back, parent).alignment_anchors().unwrap();
    let mut tagged: Vec<(i32, u64)> = anchors.iter().map(|a| (a.kind, a.station.to_bits())).collect();
    tagged.sort();
    assert_eq!(tagged, [(6, 0.0f64.to_bits()), (6, 0.0f64.to_bits()), (6, parent_end.to_bits()), (6, parent_end.to_bits())]);
    for anchor in &anchors {
        let length = anchor.element_start.distance(&anchor.element_end);
        assert!((anchor.along + anchor.remaining - length).abs() < 1e-9);
    }

    // A widening with entry and exit transitions on a straight parent.
    let mut doc = drawing();
    let parent = add_alignment(&mut doc, "AL2", &[Vector2::new(0.0, 0.0), Vector2::new(300.0, 0.0)], None).unwrap();
    let widening = Widening { start: 100.0, end: 150.0, offset: 20.0, entry: 15.0, exit: 15.0 };
    let off = add_offset_alignment_with_widenings(&mut doc, parent, "OW", 10.0, None, &[widening], None).unwrap();
    let back = roundtrip(&doc, "widening");
    let o = arch(&back, off);
    let p = o.alignment_offset_parameters().unwrap();
    let regions: Vec<(f64, f64, f64, f64, i32)> = p.regions.iter().map(|r| (r.offset, r.parent_start, r.parent_end, r.end, r.kind)).collect();
    // Nominal, widening, nominal: the widening's full offset runs from its
    // start plus the entry to its end.
    let ramp = (15.0f64 * 15.0 + 10.0 * 10.0).sqrt();
    for (region, want) in regions.iter().zip([(10.0, 0.0, 100.0, 2.0), (20.0, 115.0, 150.0, 1.0), (10.0, 165.0, 300.0, 2.0)]) {
        assert_eq!((region.0, region.1, region.2, region.4 as f64), want);
    }
    // The offset alignment's own stations keep the parent's measure over
    // the widening and add each ramp's true length (sqrt(15² + 10²) from
    // offset 10 to 20).
    assert_eq!(regions[0].3, 100.0);
    assert!((regions[1].3 - (100.0 + ramp + 35.0)).abs() < 1e-9);
    assert!((regions[2].3 - (100.0 + 2.0 * ramp + 170.0)).abs() < 1e-9);
    // Both transitions linear, of the given length.
    assert_eq!(p.transitions.iter().map(|t| (t.kind, t.length, t.radii.is_empty())).collect::<Vec<_>>(), [(1, 15.0, true), (1, 15.0, true)]);
    // The map excludes the transitions.
    assert_eq!(p.element_map, [(1, vec![3, 4, 5])]);
    // The parent gains an anchor at every distinct region or transition
    // end (the whole range on one line, so the stations are the stores).
    let parent_anchors = arch(&back, parent).alignment_anchors().unwrap();
    let mut stations: Vec<u64> = parent_anchors.iter().map(|a| a.station.to_bits()).collect();
    stations.sort();
    assert_eq!(stations, [0.0f64, 100.0, 115.0, 150.0, 165.0, 300.0].map(|s| s.to_bits()).to_vec());
    assert!(parent_anchors.iter().all(|a| a.kind == 6));
    // The ramps run from the previous offset to the widening's and back.
    let elements = o.alignment_elements().unwrap();
    let ramp = |id: i32| match elements.iter().find(|e| e.id as i32 == id).map(|e| &e.kind) {
        Some(AlignmentElementKind::Points { points }) => points.clone(),
        other => panic!("element {id}: {other:?}"),
    };
    let ramps: Vec<Vec<Vector2>> = {
        let map_ids: Vec<i32> = p.element_map.iter().flat_map(|(_, ids)| ids).copied().collect();
        let transition_ids: Vec<i32> = p.transitions.iter().map(|t| t.element).collect();
        assert_eq!(transition_ids.len(), 2);
        assert!(transition_ids.iter().all(|t| !map_ids.contains(t)));
        transition_ids.iter().map(|t| ramp(*t)).collect()
    };
    for (points, want) in ramps.iter().zip([
        [Vector2::new(100.0, -10.0), Vector2::new(115.0, -20.0)],
        [Vector2::new(150.0, -20.0), Vector2::new(165.0, -10.0)],
    ]) {
        assert!(points.len() == 2 && points.iter().zip(want).all(|(p, w)| p.distance(&w) < 1e-9), "{points:?}");
    }
}

/// 4. Curb returns: one arc, three arcs and a clothoid
///    spiral-curve-spiral between two siteless roads.
#[test]
fn rt_align_curb_returns_round_trip() {
    surface_engine();
    let v = Vector2::new;
    let mut doc = drawing();
    let a = add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(200.0, 0.0)], None).unwrap();
    let b = add_alignment(&mut doc, "AL2", &[v(100.0, -100.0), v(100.0, 100.0)], None).unwrap();
    let one = add_curb_return(&mut doc, "CR1", a, -10.0, b, -10.0, true, 10.0, (5.0, 5.0), None).unwrap();
    let three = add_curb_return_with(&mut doc, "CR2", a, -10.0, b, -10.0, true, CurbReturnCurve::ThreeCentered { first: (25.0, 6.0), middle: 10.0, last: (25.0, 6.0) }, (5.0, 5.0), None).unwrap();
    let scs = add_curb_return_with(&mut doc, "CR3", a, -10.0, b, -10.0, true, CurbReturnCurve::SpiralCurveSpiral { spiral_in: 6.0, radius: 10.0, spiral_out: 6.0, shape: acadrust::classes::aec::civil::SpiralShape::Clothoid }, (5.0, 5.0), None).unwrap();
    let back = roundtrip(&doc, "curb");

    // One arc: a connected alignment of line, free arc (the given radius),
    // line, joining the two roads.
    let r = arch(&back, one);
    assert_eq!(r.alignment_type(), Some(AlignmentType::CurbReturn));
    assert_eq!(r.alignment_connected_inputs(), Some([a.value(), b.value()]));
    let elements = r.alignment_elements().unwrap();
    assert_eq!(elements.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(matches!(elements[1].kind, AlignmentElementKind::FreeArc { radius } if radius == 10.0));
    let AlignmentElementKind::FixedLine { start, .. } = &elements[0].kind else { panic!() };
    assert!(start.distance(&v(75.0, 10.0)) < 1e-9);

    // Three arcs: one element of three arcs turning the same way, the
    // middle length 0 (it takes the rest of the turn).
    let r = arch(&back, three);
    let elements = r.alignment_elements().unwrap();
    assert!(matches!(elements[1].kind, AlignmentElementKind::ThreeCenteredArc { arcs } if arcs == [(25.0, 6.0), (10.0, 0.0), (25.0, 6.0)]));

    // Clothoid spiral-curve-spiral: the lines keep ids 1 and 3, the spiral
    // in, the fixed arc and the spiral out take 4 to 6; the curve
    // parameters are kept in a JSON text of the record.
    let r = arch(&back, scs);
    let elements = r.alignment_elements().unwrap();
    assert_eq!(elements.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 3, 4, 5, 6]);
    let kinds: Vec<AlignmentPiece> = r.alignment_pieces().iter().map(|p| p.0).collect();
    assert_eq!(kinds, [AlignmentPiece::Line, AlignmentPiece::Spiral, AlignmentPiece::Curve, AlignmentPiece::Spiral, AlignmentPiece::Line]);
    match (&elements[2].kind, &elements[4].kind) {
        (AlignmentElementKind::SpiralIn { length, radius, shape: acadrust::classes::aec::civil::SpiralShape::Clothoid, .. }, AlignmentElementKind::SpiralOut { length: out, radius: r_out, shape: acadrust::classes::aec::civil::SpiralShape::Clothoid, .. }) => {
            assert_eq!((length, radius), (&6.0, &10.0));
            assert_eq!((out, r_out), (&6.0, &10.0));
        }
        other => panic!("spirals: {other:?}"),
    }
    assert!(matches!(elements[3].kind, AlignmentElementKind::FixedArc { .. }));
    let json = r.alignment_layout_json().unwrap();
    for want in ["\"CurveType\": 4", "\"CurveRadius\": 10", "\"SpiralInLength\": 6", "\"SpiralOutLength\": 6", "\"SpiralType\": 256", "\"Greater180\": false"] {
        assert!(json.contains(want), "missing {want} in {json}");
    }
}

/// 4b. Curb return quadrant profiles (the width-shift form, the 2026-11-30
///     W1/W2 harvest): the plan stays [line, free arc, line] under the width
///     shift, the arc is the quarter circle (L = R·pi/2), the shift is local
///     to the widened quadrant, and the widened quadrant's profile re-solves
///     from [tangent, tangent, parabola] to [tangent, tangent, parabola,
///     tangent]. The typed profile values are the harvest's decoded W1/W2
///     records (N-variant map; the plan coordinates differ — different
///     drawing origin).
#[test]
fn rt_align_curb_return_quadrant_profiles_round_trip() {
    surface_engine();
    let v = Vector2::new;
    let mut doc = drawing();
    // The crossing roads (perpendicular, so the curb return's arc is the
    // quarter circle) with profiles, offset alignments and lane offset
    // profiles at the harvest's offsets.
    let a = add_alignment(&mut doc, "Second Street", &[v(0.0, 0.0), v(200.0, 0.0)], None).unwrap();
    let b = add_alignment(&mut doc, "First Street", &[v(100.0, -100.0), v(100.0, 100.0)], None).unwrap();
    let pa = add_profile(&mut doc, a, "PA", &[v(0.0, 46.0), v(100.0, 51.0), v(200.0, 49.0)], &[30.0], None).unwrap();
    let pb = add_profile(&mut doc, b, "PB", &[v(0.0, 46.0), v(100.0, 50.0), v(200.0, 48.0)], &[30.0], None).unwrap();
    let slope = -0.02;
    let lane = |doc: &mut CadDocument, road: Handle, p: Handle, offset: f64, tag: &str| {
        let off = add_offset_alignment(doc, road, format!("OFF{tag}").as_str(), offset, None, None).unwrap();
        add_offset_profile(doc, p, off, format!("OP{tag}").as_str(), slope, None).unwrap()
    };
    let wide_l = lane(&mut doc, a, pa, -10.0, "-SS-L10");
    lane(&mut doc, a, pa, 10.0, "-SS-R10");
    let wide_d = lane(&mut doc, a, pa, 3.5, "-SS-R3.5");
    let thru_l = lane(&mut doc, b, pb, -3.0, "-FS-L3");
    let thru_r = lane(&mut doc, b, pb, 3.0, "-FS-R3");

    // W2 (widened): the entering road's offset region at 10.000, curb
    // return radius 15, the profile re-solved to four pieces over the
    // longer plan chain. PVI elevations and the parabola's curve length
    // are the harvest's decoded values; the stations follow our solved
    // chain (start 0, the entry overlap 10, the arc's end, the length).
    let arc15 = 15.0f64 * std::f64::consts::FRAC_PI_2;
    let total15 = 10.0 + arc15 + 10.0;
    let w2 = CurbReturnProfile {
        name: "Second Street - First Street - NE - Quadrant - Profile".into(),
        pvis: vec![v(0.0, 45.74358420161566), v(10.0, 46.243584201615185), v(10.0 + arc15 + 2.5853559936245248, 46.77238989537527), v(total15, 46.27343920654735)],
        curves: vec![VerticalCurve::None, VerticalCurve::Parabola(5.1707119872490495)],
        incoming: wide_l,
        outgoing: thru_l,
    };
    let cr_w2 = add_curb_return_with_profile(&mut doc, "Second Street - First Street - NE - Quadrant", a, -10.0, b, -3.0, true, CurbReturnCurve::Arc(15.0), (10.0, 10.0), &w2, None).unwrap();

    // W1 (default) on the unwidened side: offsets 3.000/3.500, radius 10,
    // the base profile of three pieces. Its SE quadrant is byte-identical
    // between W1 and W2 — the shift is local to the widened quadrant's
    // parameters, and this curb return's records carry none of them.
    let arc10 = 10.0f64 * std::f64::consts::FRAC_PI_2;
    let total10 = 10.0 + arc10 + 10.0;
    let w1 = CurbReturnProfile {
        name: "Second Street - First Street - SE - Quadrant - Profile".into(),
        pvis: vec![v(0.0, 46.479410288770424), v(10.0, 46.78594515233598), v(10.0 + arc10 + 5.0, 46.62358900040342), v(total10, 46.1235890004043)],
        curves: vec![VerticalCurve::None, VerticalCurve::Parabola(9.999999999985526)],
        incoming: thru_r,
        outgoing: wide_d,
    };    let cr_w1 = add_curb_return_with_profile(&mut doc, "Second Street - First Street - SE - Quadrant", b, 3.0, a, -3.5, false, CurbReturnCurve::Arc(10.0), (10.0, 10.0), &w1, None).unwrap();

    let back = roundtrip(&doc, "curbprofile");

    // W2's plan: the invariant three-element form, the given radius, the
    // quarter arc, the entry and exit tangents of 10, and the profile of
    // four pieces with the exit parabola.
    let r = arch(&back, cr_w2);
    assert_eq!(r.alignment_type(), Some(AlignmentType::CurbReturn));
    let elements = r.alignment_elements().unwrap();
    assert_eq!(elements.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 3]);
    let line_of = |e: &AlignmentElement| match &e.kind {
        AlignmentElementKind::FixedLine { start, end } => Some((*start, *end)),
        _ => None,
    };
    let (in_a, in_b) = line_of(&elements[0]).unwrap();
    let (out_a, out_b) = line_of(&elements[2]).unwrap();
    assert!((in_b - in_a).length() - 10.0 < 1e-9);
    assert!((out_b - out_a).length() - 10.0 < 1e-9);
    assert!(matches!(elements[1].kind, AlignmentElementKind::FreeArc { radius } if radius == 15.0));
    // The quarter arc: the tangents meet at a right angle, so the chain's
    // total is 10 + R·pi/2 + 10 (the application's solver leaves the last
    // bits: 43.56194490206248).
    let (d_in, d_out) = (in_b - in_a, out_b - out_a);
    assert!(d_in.dot(&d_out).abs() / (d_in.length() * d_out.length()) < 1e-12);
    assert!((total15 - 43.561944902018986).abs() < 1e-9);
    // The alignment's record lists its quadrant profile (soft pointer and
    // the start anchor its identifier ties).
    let prof_w2 = profile_by_name(&back, "Second Street - First Street - NE - Quadrant - Profile");
    assert!(r.typed_handles().iter().any(|h| h.0 == prof_w2.value()));
    assert!(r.alignment_anchors().unwrap().iter().any(|a| a.kind == 32763));

    let p = arch(&back, prof_w2);
    let pieces: Vec<ProfilePiece> = p.profile_pieces().iter().map(|(k, _)| *k).collect();
    assert_eq!(pieces, [ProfilePiece::Tangent, ProfilePiece::Tangent, ProfilePiece::Parabola, ProfilePiece::Tangent]);
    let pvis = p.profile_pvis();
    assert_eq!(pvis.len(), 4);
    assert_eq!(pvis[2].curve_length.to_bits(), 5.1707119872490495f64.to_bits());
    assert!((pvis[3].point.x - 43.561944902018986).abs() < 1e-9);
    // The profile joins the two lane offset profiles and the curb return.
    let refs: Vec<u64> = p.typed_handles().iter().map(|h| h.0).collect();
    for want in [wide_l.value(), thru_l.value(), cr_w2.value()] {
        assert!(refs.contains(&want), "missing {want} in {refs:?}");
    }

    // W1's plan: radius 10, the same form, and the base profile of three
    // pieces; the widened quadrant's records name none of its width shift.
    let r = arch(&back, cr_w1);
    let elements = r.alignment_elements().unwrap();
    assert!(matches!(elements[1].kind, AlignmentElementKind::FreeArc { radius } if radius == 10.0));
    let p = arch(&back, profile_by_name(&back, "Second Street - First Street - SE - Quadrant - Profile"));
    let pieces: Vec<ProfilePiece> = p.profile_pieces().iter().map(|(k, _)| *k).collect();
    assert_eq!(pieces, [ProfilePiece::Tangent, ProfilePiece::Tangent, ProfilePiece::Parabola]);
    let pvis = p.profile_pvis();
    assert_eq!(pvis[2].curve_length.to_bits(), 9.999999999985526f64.to_bits());

    // The refusals: a profile not spanning its curb return, a curve that
    // does not fit, and lanes that are not profiles.
    let short = CurbReturnProfile { pvis: w2.pvis[..3].to_vec(), curves: vec![VerticalCurve::None, VerticalCurve::Parabola(5.1707119872490495)], incoming: wide_l, outgoing: thru_l, name: "short".into() };
    add_curb_return_with_profile(&mut doc, "X", a, -10.0, b, -3.0, true, CurbReturnCurve::Arc(15.0), (10.0, 10.0), &short, None).unwrap_err();
    let steep = CurbReturnProfile { pvis: vec![v(0.0, 0.0), v(10.0, 20.0), v(total15, 0.0)], curves: vec![VerticalCurve::None, VerticalCurve::Parabola(100.0)], incoming: wide_l, outgoing: thru_l, name: "steep".into() };
    add_curb_return_with_profile(&mut doc, "Y", a, -10.0, b, -3.0, true, CurbReturnCurve::Arc(15.0), (10.0, 10.0), &steep, None).unwrap_err();
    let nolane = CurbReturnProfile { incoming: Handle::NULL, outgoing: thru_l, ..w2.clone() };
    add_curb_return_with_profile(&mut doc, "Z", a, -10.0, b, -3.0, true, CurbReturnCurve::Arc(15.0), (10.0, 10.0), &nolane, None).unwrap_err();
}

/// A quadrant profile by name in the reopened drawing.
fn profile_by_name(doc: &CadDocument, name: &str) -> Handle {
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                if a.dxf_name == "AECC_PROFILE" && a.profile_name().as_deref() == Some(name) {
                    return x.common.handle;
                }
            }
        }
    }
    panic!("profile {name} not found");
}

/// 5. Layout profiles: parabolas by length, K, radius and through a point,
///    circulars by radius, length and through a point, and an asymmetric
///    parabola.
#[test]
fn rt_align_layout_profiles_round_trip() {
    surface_engine();
    let v = Vector2::new;
    let mut doc = drawing();
    let al = add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(300.0, 0.0)], None).unwrap();
    let pvis3 = [v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)];
    let by_length = add_profile(&mut doc, al, "PA", &pvis3, &[30.0], None).unwrap();
    let by_k = add_profile_with_curves(&mut doc, al, "PB", &pvis3, &[VerticalCurve::ParabolaK(0.5)], None).unwrap();
    let by_radius = add_profile_with_curves(&mut doc, al, "PC", &pvis3, &[VerticalCurve::ParabolaRadius(50.0)], None).unwrap();
    let by_point = add_profile_with_curves(&mut doc, al, "PD", &pvis3, &[VerticalCurve::ParabolaThrough(v(50.0, 18.0))], None).unwrap();
    let circ = add_profile_with_curves(&mut doc, al, "PE", &pvis3, &[VerticalCurve::Circular(50.0)], None).unwrap();
    let circ_len = add_profile_with_curves(&mut doc, al, "PF", &pvis3, &[VerticalCurve::CircularLength(15.0)], None).unwrap();
    let circ_point = add_profile_with_curves(&mut doc, al, "PG", &pvis3, &[VerticalCurve::CircularThrough(v(50.0, 18.0))], None).unwrap();
    let pvis5 = [v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0), v(150.0, 25.0), v(250.0, 18.0)];
    let mixed = add_profile_with_curves(&mut doc, al, "PH", &pvis5, &[VerticalCurve::Circular(50.0), VerticalCurve::Asymmetric { before: 8.0, after: 12.0 }, VerticalCurve::Parabola(20.0)], None).unwrap();
    let back = roundtrip(&doc, "profiles");

    let pieces = |h: Handle| arch(&back, h).profile_pieces();
    let curve_span = |h: Handle| {
        let curve = &pieces(h)[1].1;
        (curve[0].x, curve[curve.len() - 1].x)
    };
    let near = |a: f64, b: f64, tol: &str| assert!((a - b).abs() < 1e-6, "{tol}: {a} vs {b}");

    // The parabola of length 30 at PVI (50, 20) between the grades 0.2 and
    // -0.1: tangents meet it at 35 and 65.
    assert_eq!(pieces(by_length).iter().map(|p| p.0).collect::<Vec<_>>(), [ProfilePiece::Tangent, ProfilePiece::Parabola, ProfilePiece::Tangent]);
    let (from, to) = curve_span(by_length);
    near(from, 35.0, "parabola start");
    near(to, 65.0, "parabola end");
    // The PVIs: the joints with the curve's length at the PVI.
    let pvis = arch(&back, by_length).profile_pvis();
    assert_eq!(pvis.len(), 3);
    assert_eq!(pvis[1].point.x, 50.0);
    assert!((pvis[1].point.y - 20.0).abs() < 1e-9);
    assert_eq!(pvis[1].curve_length, 30.0);

    // By K and by radius: K 0.5 and radius 50 both give length
    // 100 * K * |grade change| = 15 (stations 42.5 to 57.5).
    for h in [by_k, by_radius] {
        let (from, to) = curve_span(h);
        near(from, 42.5, "K/radius start");
        near(to, 57.5, "K/radius end");
    }
    // Through the point (50, 18): stations 70/3 to 230/3.
    let (from, to) = curve_span(by_point);
    near(from, 70.0 / 3.0, "point start");
    near(to, 230.0 / 3.0, "point end");

    // Circular curves: of radius 50 the application starts at 42.6636; by
    // horizontal length 15 and through the point (50, 18) as sampled.
    let (from, _) = curve_span(circ);
    near(from, 42.663_583_344, "circular start");
    let (from, to) = curve_span(circ_len);
    near(from, 42.554880987, "circular length start");
    near(to, 57.554880987, "circular length end");
    let (from, to) = curve_span(circ_point);
    near(from, 23.673140622, "circular point start");
    near(to, 76.714991262, "circular point end");

    // The mixed profile: tangent, circular, tangent, asymmetric parabola
    // (8 before, 12 after its PVI), tangent, parabola, tangent.
    let kinds: Vec<ProfilePiece> = pieces(mixed).iter().map(|p| p.0).collect();
    assert_eq!(kinds, [ProfilePiece::Tangent, ProfilePiece::Circular, ProfilePiece::Tangent, ProfilePiece::AsymmetricParabola, ProfilePiece::Tangent, ProfilePiece::Parabola, ProfilePiece::Tangent]);
    let run = pieces(mixed);
    let (from, to) = (run[3].1[0].x, run[3].1[run[3].1.len() - 1].x);
    near(from, 92.0, "asymmetric start");
    near(to, 112.0, "asymmetric end");
    let pvis = arch(&back, mixed).profile_pvis();
    assert_eq!(pvis.len(), 5);
    assert_eq!(pvis[2].curve_length, 20.0);
    assert!((pvis[2].point.x - 100.0).abs() < 1e-9 && (pvis[2].point.y - 15.0).abs() < 1e-9);
    assert_eq!(pvis[3].curve_length, 20.0);
}

/// 6. Profiles laid out entity by entity: fixed tangents and parabolas,
///    floating parabolas, floating and free tangents.
#[test]
fn rt_align_profile_entities_round_trip() {
    surface_engine();
    let v = Vector2::new;
    let mut doc = drawing();
    let al = add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(200.0, 0.0)], None).unwrap();
    let t1 = ProfileEntity::Tangent { start: v(0.0, 10.0), end: v(40.0, 18.0) };
    let three = add_profile_entities(&mut doc, al, "P3", &[
        t1,
        ProfileEntity::ParabolaThreePoints { start: v(40.0, 18.0), middle: v(50.0, 19.5), end: v(60.0, 19.0) },
        ProfileEntity::Tangent { start: v(60.0, 19.0), end: v(100.0, 15.0) },
        ProfileEntity::ParabolaTwoPointsK { start: v(100.0, 15.0), end: v(150.0, 11.0), k: 5.0, crest: false },
        ProfileEntity::Tangent { start: v(150.0, 11.0), end: v(200.0, 14.0) },
    ], None).unwrap();
    let p1 = ProfileEntity::ParabolaThreePoints { start: v(0.0, 10.0), middle: v(25.0, 12.0), end: v(50.0, 11.0) };
    let p2 = ProfileEntity::ParabolaThreePoints { start: v(120.0, 15.0), middle: v(150.0, 16.0), end: v(180.0, 15.0) };
    let floating = add_profile_entities(&mut doc, al, "P4", &[p1, ProfileEntity::FloatingTangent { through: v(150.0, 14.0) }], None).unwrap();
    let free = add_profile_entities(&mut doc, al, "P5", &[p1, ProfileEntity::FreeTangent, p2], None).unwrap();
    let back = roundtrip(&doc, "entities");

    // Ids in station order, each marked true for a curve, with a fixed
    // tangent's end station.
    let ids = arch(&back, three).profile_entity_ids();
    assert_eq!(ids.len(), 5);
    assert!(ids.iter().enumerate().all(|(i, (id, _, _))| *id == i as i32 + 1));
    assert_eq!(ids.iter().map(|(_, curve, _)| *curve).collect::<Vec<_>>(), [false, true, false, true, false]);
    assert_eq!(ids.iter().map(|(_, _, end)| *end).collect::<Vec<_>>(), [Some(40.0), None, Some(100.0), None, Some(200.0)]);

    let pieces = |h: Handle| arch(&back, h).profile_pieces();
    // The fixed parabolas stand on their points.
    let p = pieces(three);
    assert_eq!(p.iter().map(|x| x.0).collect::<Vec<_>>(), [ProfilePiece::Tangent, ProfilePiece::Parabola, ProfilePiece::Tangent, ProfilePiece::Parabola, ProfilePiece::Tangent]);
    assert!(p[1].1[0].distance(&v(40.0, 18.0)) < 1e-9 && p[1].1[p[1].1.len() - 1].distance(&v(60.0, 19.0)) < 1e-9);

    // The floating tangent leaves the parabola where its grade reaches the
    // point (station 25.836).
    let p = pieces(floating);
    assert_eq!(p.iter().map(|x| x.0).collect::<Vec<_>>(), [ProfilePiece::Parabola, ProfilePiece::Tangent]);
    assert!((p[1].1[0].x - 25.836129785405483).abs() < 1e-9);

    // The free tangent touches the parabolas on both sides (22.102 to
    // 134.741).
    let p = pieces(free);
    assert_eq!(p.iter().map(|x| x.0).collect::<Vec<_>>(), [ProfilePiece::Parabola, ProfilePiece::Tangent, ProfilePiece::Parabola]);
    let tangent = &p[1].1;
    assert!((tangent[0].x - 22.102416604041473).abs() < 1e-9 && (tangent[tangent.len() - 1].x - 134.74121986472957).abs() < 1e-9);
}

/// 7. Surface profiles: structurally a layout profile with no entities —
///    the chainless form stores no elevations (the application samples the
///    surface), so only the structure is asserted. The sampled chain is a
///    separate form the application records (see
///    tests/civil_write_surface_profile_chains.rs).
#[test]
fn rt_align_surface_profile_round_trip() {
    surface_engine();
    let v = Vector2::new;
    let mut doc = drawing();
    let al = add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
    let pts = [(0.0, -10.0), (100.0, -10.0), (0.0, 10.0), (100.0, 10.0)].map(|(x, y)| acadrust::types::Vector3::new(x, y, 5.0));
    let s = add_tin_surface(&mut doc, "S1", &pts, None).unwrap();
    let eg = add_surface_profile(&mut doc, al, s, "EG", 5.0, Some((10.0, 90.0)), None).unwrap();
    let back = roundtrip(&doc, "surface");

    let p = arch(&back, eg);
    assert_eq!(p.profile_name().as_deref(), Some("EG"));
    // No entities, so no elevations: the application samples the surface
    // when it rebuilds (the documented limitation).
    assert!(p.profile_pieces().is_empty());
    assert!(p.profile_pvis().is_empty());
    // The alignment is the reference before the surface.
    let refs = p.typed_handles();
    assert_eq!((refs[12].0, refs[13].0), (al.value(), s.value()));
    // The alignment lists the profile without an anchor.
    let a = arch(&back, al);
    assert!(a.typed_handles().iter().any(|r| r.0 == eg.value()));
    assert!(a.alignment_anchors().unwrap().is_empty());
}

/// 8. Offset profiles: the source profile copied to the offset alignment's
///    stations and raised by the slope across the offset, cut where the
///    offset alignment's elements change.
#[test]
fn rt_align_offset_profile_round_trip() {
    surface_engine();
    let v = Vector2::new;
    let mut doc = drawing();
    let al = add_alignment_with_curves(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0), v(200.0, 50.0)], &[VertexCurve::Arc(80.0)], None).unwrap();
    let fg = add_profile(&mut doc, al, "FG", &[v(0.0, 10.0), v(85.0, 15.0), v(200.0, 13.0)], &[30.0], None).unwrap();
    let off = add_offset_alignment(&mut doc, al, "OFF", -10.0, None, None).unwrap();
    let op = add_offset_profile(&mut doc, fg, off, "OP", 0.02, None).unwrap();
    let back = roundtrip(&doc, "offprofile");

    let p = arch(&back, op);
    let o = p.profile_offset().unwrap();
    assert_eq!((o.source, o.slope, o.offset), (fg.value(), 0.02, -10.0));
    // The parent's length (the writer's computed range end) ends the
    // slope's station range; it is the same value the offset alignment
    // stores as its region's end.
    let parent_end = arch(&back, off).alignment_offset_parameters().unwrap().regions[0].parent_end;
    assert_eq!(o.parent_length, parent_end);
    // The source's parabola crosses the arc's start, so it is cut in two;
    // the map follows the source's entities.
    assert_eq!(o.entity_map, [(1, vec![1]), (2, vec![4, 5]), (3, vec![2, 3])]);
    // Raised by slope * |offset|: 10 + 0.02 * 10 = 10.2 at the start.
    let pvis = p.profile_pvis();
    assert!((pvis[0].point.y - 10.2).abs() < 1e-12);
    assert!((pvis[pvis.len() - 1].point.x - 195.3635239099919).abs() < 1e-9);
    // The parent's anchors: the offset alignment's range ends (kind 6),
    // the source profile's start anchor (kind 32763), the offset
    // profile's (kind 9 at the source's start, 0 at its end station — the
    // source's stations, here 0 to 200).
    let parent_anchors = arch(&back, al).alignment_anchors().unwrap();
    let mut tagged: Vec<(i32, u64)> = parent_anchors.iter().map(|a| (a.kind, a.station.to_bits())).collect();
    tagged.sort();
    assert_eq!(tagged, [(0, 200.0f64.to_bits()), (6, 0.0f64.to_bits()), (6, parent_end.to_bits()), (9, 0.0f64.to_bits()), (32763, 0.0f64.to_bits())]);
    for (station, id) in &o.anchors {
        let at = parent_anchors.iter().find(|a| a.id == *id).unwrap();
        assert_eq!(at.station, *station);
    }
    let own = arch(&back, off).alignment_anchors().unwrap();
    assert_eq!(own.len(), 2);
    assert!(own.iter().any(|a| a.kind == 32763));
}

/// The application stores a created-by name before the alignment's own
/// (2027 samples): the reader must not take the author for the name.
/// Oracle: the application reads the three alignments of the tutorials'
/// Sections-Project-Objects.dwg as "Centerline (1)", "Left (1)" and
/// "Right (1)" (execute_civil_code `Alignment.Name`, 2026-11-23).
#[test]
fn an_app_written_alignments_name_is_not_its_created_by_name() {
    surface_engine();
    // The application's tutorial drawing, from `ACADRUST_CIVIL_TUTORIALS_DIR`.
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    let path = std::path::Path::new(&dir).join("Sections-Project-Objects.dwg");
    if !path.exists() {
        return;
    }
    let doc = DwgReader::from_file(&path).unwrap().read().unwrap();
    let names: Vec<String> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_ALIGNMENT" => a.alignment_name(),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(names, vec!["Centerline (1)".to_string(), "Left (1)".to_string(), "Right (1)".to_string()]);
}

/// The application's parameterless offsets decode Offset through the
/// type head's parameterless confirm (`BL 0 (m), BL 2 (code)` closing
/// `BL 2, 2, 2, BL 0, BL 0`), and the drawing's real-form centerline
/// keeps its honest refusal: its superelevation block carries curves
/// whose settings template run has no derivable length (see
/// `real_superelevation` in `alignment.rs`).
#[test]
fn the_parameterless_offsets_decode_and_the_real_form_stays_refused() {
    surface_engine();
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    let path = std::path::Path::new(&dir).join("Sections-Project-Objects.dwg");
    if !path.exists() {
        return;
    }
    let doc = DwgReader::from_file(&path).unwrap().read().unwrap();
    let mut types: Vec<(String, Option<AlignmentType>)> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_ALIGNMENT" => {
                    a.alignment_name().map(|n| (n, a.alignment_type()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    types.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        types,
        vec![
            ("Centerline (1)".to_string(), None),
            ("Left (1)".to_string(), Some(AlignmentType::Offset)),
            ("Right (1)".to_string(), Some(AlignmentType::Offset)),
        ]
    );
}

/// 3b. Transitions over arcs and chained widenings: a ramp crossing an arc
///     keeps four points (start, the arc's midpoint, the boundary, its
///     end), and chained widenings share the transition between them —
///     one ramp joining the two regions' offsets.
#[test]
fn rt_align_transitions_over_arcs_round_trip() {
    surface_engine();
    let v = Vector2::new;
    // A parent with two 90-degree fillet arcs of radius 50: the solved
    // spans run line 0..50, arc 50..128.5398, line ..150, arc ..228.5398,
    // line ..478.5398.
    let parent = |doc: &mut CadDocument| add_alignment_with_curves(doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0), v(100.0, 200.0), v(400.0, 200.0)], &[VertexCurve::Arc(50.0), VertexCurve::Arc(50.0)], None).unwrap();
    let mut doc = drawing();
    let p = parent(&mut doc);
    let back = roundtrip(&doc, "transitions_over_arcs_parent");
    let spans = match back.get_entity(p) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.alignment_pieces_with_curvature(),
            _ => panic!("not an arch entity"),
        },
        _ => panic!("parent missing"),
    };
    let arc: Vec<(f64, f64)> = spans
        .iter()
        .filter(|(kind, k, _)| *kind == AlignmentPiece::Curve && k.abs() > 0.0)
        .scan(0.0, |at, (_, _, pts)| {
            let len: f64 = pts.windows(2).map(|w| w[0].distance(&w[1])).sum();
            let span = (*at, *at + len);
            *at += len;
            Some(span)
        })
        .collect();
    assert_eq!(arc.len(), 2, "two fillet arcs: {spans:?}");

    // Two chained widenings: full offsets [50, 100] at 20 and [150, 160]
    // at 40, the shared transition 100..150 joining 20 to 40 over the
    // first arc's tail and the line after it.
    let mut doc = drawing();
    let parent = parent(&mut doc);
    let ws = [
        Widening { start: 20.0, end: 100.0, offset: 20.0, entry: 30.0, exit: 50.0 },
        Widening { start: 100.0, end: 160.0, offset: 40.0, entry: 50.0, exit: 50.0 },
    ];
    let off = add_offset_alignment_with_widenings(&mut doc, parent, "OR", 10.0, None, &ws, None).unwrap();
    let back = roundtrip(&doc, "transitions_over_arcs_shared");
    let (o, elements) = match back.get_entity(off) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => (a.alignment_offset_parameters().expect("decodes"), a.alignment_elements().unwrap()),
            _ => panic!("not an arch entity"),
        },
        _ => panic!("offset missing"),
    };
    // Regions: nominal 0..20 at 10, widening 50..100 at 20, widening
    // 150..250 at 40, nominal 300.. at 10.
    assert_eq!(o.regions.len(), 4, "{:?}", o.regions);
    assert_eq!(o.regions.iter().map(|r| (r.offset, r.kind)).collect::<Vec<_>>(), [(10.0, 2), (20.0, 1), (40.0, 1), (10.0, 2)]);
    // One shared transition per gap: three ramps, the middle one the
    // shared 20-to-40 one.
    assert_eq!(o.transitions.len(), 3, "{:?}", o.transitions);
    assert_eq!(o.transitions.iter().map(|t| (t.kind, t.length, t.radii.is_empty())).collect::<Vec<_>>(), [(1, 30.0, true), (1, 50.0, true), (1, 50.0, true)]);
    // The ramp kinds: the shared ramp crosses the first arc's tail and the
    // line after it (start, the arc's midpoint, the boundary, its end);
    // the others lie on one line (start, end).
    let piece = |id: i32| elements.iter().find(|e| i32::from(e.id) == id).unwrap();
    let kinds: Vec<usize> = o.transitions.iter().map(|t| match &piece(t.element).kind {
        AlignmentElementKind::Points { points } => points.len(),
        other => panic!("transition {other:?}"),
    }).collect();
    assert_eq!(kinds, [2, 4, 2], "start, arc midpoint, boundary, end per crossing ramp");
    // The crossing ramp's points sit at the recorded stations: its start,
    // its end, the arc's midpoint halfway along its arc subrange and the
    // arc's end boundary. Its ends join the neighboring regions' pieces
    // exactly.
    let crossing = &piece(o.transitions[1].element).kind;
    let AlignmentElementKind::Points { points } = crossing else { panic!() };
    let (first, last) = (points[0], points[points.len() - 1]);
    let region_piece = |region: &acadrust::classes::aec::civil::OffsetRegion, first_point: bool| {
        let id = if first_point { region.first_element } else { region.last_element };
        match &piece(id).kind {
            AlignmentElementKind::FixedLine { start, end } => if first_point { *start } else { *end },
            AlignmentElementKind::FixedArc { start, end, .. } => if first_point { *start } else { *end },
            other => panic!("region piece {other:?}"),
        }
    };
    // The ramp ends where the first widening's region ends and where the
    // second's begins.
    assert_eq!(first, region_piece(&o.regions[1], false), "the shared ramp starts at the first widening's end");
    assert_eq!(last, region_piece(&o.regions[2], true), "the shared ramp ends at the second widening's start");
}

/// The elements of `elements` in station order: from the element nothing
/// comes into, along the `next` links.
fn station_chain(elements: &[AlignmentElement]) -> Vec<AlignmentElementKind> {
    let mut out = Vec::new();
    let mut at = elements.iter().find(|e| e.previous == 0);
    while let Some(e) = at {
        out.push(e.kind.clone());
        at = if e.next == 0 { None } else { elements.iter().find(|x| x.id == e.next) };
    }
    out
}

/// 9. Spanning arcs: a fixed arc through three points (corpus gap #9 —
///    the Sections-Project-Objects alignments carry fixed arcs) and a free
///    arc fitted between two lines that do not share a vertex. Both
///    replace the segment between their end vertices, which gets no line.
#[test]
fn rt_align_spanning_arcs_round_trip() {
    surface_engine();
    use AlignmentElementKind::{FixedArc, FixedLine, FreeArc};
    let v = Vector2::new;
    let mut doc = drawing();
    // A fixed arc from (100, 0) through (150, 40) to (200, 0): not tangent
    // to the lines, which keep those vertices as their ends.
    let mid = v(150.0, 40.0);
    let fixed = add_alignment_with_curves(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0), v(200.0, 0.0), v(300.0, 0.0)], &[VertexCurve::FixedArc { mid }, VertexCurve::None], None).unwrap();
    // A free arc replacing the middle segment: fitted tangent to the two
    // written lines, whose ends stand at the arc's ends.
    let free = add_alignment_with_curves(&mut doc, "AL2", &[v(0.0, 0.0), v(300.0, 0.0), v(200.0, 50.0), v(150.0, 150.0)], &[VertexCurve::FreeArc(50.0), VertexCurve::None], None).unwrap();
    let back = roundtrip(&doc, "spanning");

    let a = arch(&back, fixed);
    let elements = a.alignment_elements().unwrap();
    // Two lines and the arc, ids lines-first, linked line - arc - line.
    assert_eq!(elements.iter().map(|e| (e.id, e.previous, e.next)).collect::<Vec<_>>(), [(1, 0, 3), (2, 3, 0), (3, 1, 2)]);
    assert_eq!(elements[0].kind, FixedLine { start: v(0.0, 0.0), end: v(100.0, 0.0) });
    assert_eq!(elements[1].kind, FixedLine { start: v(200.0, 0.0), end: v(300.0, 0.0) });
    assert_eq!(elements[2].kind, FixedArc { start: v(100.0, 0.0), mid, end: v(200.0, 0.0) });
    // The solved run keeps the stored ends (the arc is not tangent to the
    // lines) and stands on the three points.
    let pieces = a.alignment_pieces();
    assert_eq!(pieces.iter().map(|p| p.0).collect::<Vec<_>>(), [AlignmentPiece::Line, AlignmentPiece::Curve, AlignmentPiece::Line]);
    assert_eq!((pieces[0].1[0], pieces[0].1[pieces[0].1.len() - 1]), (v(0.0, 0.0), v(100.0, 0.0)));
    assert_eq!((pieces[2].1[0], pieces[2].1[pieces[2].1.len() - 1]), (v(200.0, 0.0), v(300.0, 0.0)));
    let run = a.alignment_polylines();
    assert_eq!(run.len(), 1);
    // The solved arc runs on the circle through the three stored points.
    let (a2, b2, c2) = (v(100.0, 0.0), mid, v(200.0, 0.0));
    let d = 2.0 * (a2.x * (b2.y - c2.y) + b2.x * (c2.y - a2.y) + c2.x * (a2.y - b2.y));
    let center = Vector2::new(
        ((a2.x * a2.x + a2.y * a2.y) * (b2.y - c2.y) + (b2.x * b2.x + b2.y * b2.y) * (c2.y - a2.y) + (c2.x * c2.x + c2.y * c2.y) * (a2.y - b2.y)) / d,
        ((a2.x * a2.x + a2.y * a2.y) * (c2.x - b2.x) + (b2.x * b2.x + b2.y * b2.y) * (a2.x - c2.x) + (c2.x * c2.x + c2.y * c2.y) * (b2.x - a2.x)) / d,
    );
    let radius = center.distance(&a2);
    let curve = &pieces[1].1;
    assert!(curve.iter().all(|p| (p.distance(&center) - radius).abs() < 1e-6 * radius), "the arc runs on the circle through its three points");

    // The free arc between the non-adjacent lines.
    let a = arch(&back, free);
    let elements = a.alignment_elements().unwrap();
    assert_eq!(elements.iter().map(|e| (e.id, e.previous, e.next)).collect::<Vec<_>>(), [(1, 0, 3), (2, 3, 0), (3, 1, 2)]);
    assert_eq!(elements[2].kind, FreeArc { radius: 50.0 });
    assert_eq!(elements[0].kind, FixedLine { start: v(0.0, 0.0), end: v(300.0, 0.0) });
    assert_eq!(elements[1].kind, FixedLine { start: v(200.0, 50.0), end: v(150.0, 150.0) });
    let pieces = a.alignment_pieces();
    assert_eq!(pieces.iter().map(|p| p.0).collect::<Vec<_>>(), [AlignmentPiece::Line, AlignmentPiece::Curve, AlignmentPiece::Line]);
    // The arc is fitted tangent to the two lines, of the given radius: it
    // leaves the first line where it touches it and hands over to the
    // second there.
    let curvature = a.alignment_pieces_with_curvature()[1].1;
    assert!((curvature * 50.0 - 1.0).abs() < 1e-9, "radius 50 vs curvature {curvature}");
    let (line0, arc, line1) = (&pieces[0].1, &pieces[1].1, &pieces[2].1);
    assert_eq!(line0[line0.len() - 1], arc[0], "the arc starts where the first line ends");
    assert_eq!(arc[arc.len() - 1], line1[0], "the arc ends where the second line starts");
    assert!(line0[line0.len() - 1].y.abs() < 1e-9, "the arc leaves on the first line's carrier");
    let (b, t) = (v(200.0, 50.0), v(150.0, 150.0));
    let on_second = line1[0] - b;
    let along = t - b;
    let s = on_second.dot(&along) / along.dot(&along);
    assert!((0.0..=1.0).contains(&s), "the arc arrives on the second line: s={s}");

    // The refusals: a spanning free arc at the last inner vertex has no
    // line after it to be fitted to, and it needs written lines on either
    // side (not another spanning arc's place).
    let mut doc = drawing();
    add_alignment_with_curves(&mut doc, "AL3", &[v(0.0, 0.0), v(100.0, 0.0), v(200.0, 50.0)], &[VertexCurve::FreeArc(50.0)], None).unwrap_err();
    add_alignment_with_curves(&mut doc, "AL4", &[v(0.0, 0.0), v(100.0, 0.0), v(200.0, 50.0), v(300.0, 50.0), v(400.0, 0.0)], &[VertexCurve::FreeArc(50.0), VertexCurve::FreeArc(50.0), VertexCurve::None], None).unwrap_err();
    // A fixed arc may close the alignment (its ends are its vertices).
    add_alignment_with_curves(&mut doc, "AL5", &[v(0.0, 0.0), v(100.0, 0.0), v(200.0, 0.0), v(300.0, 0.0)], &[VertexCurve::None, VertexCurve::FixedArc { mid }], None).unwrap();
}

/// The corpus gate for gap #9: rebuilding the three alignments of the
/// tutorials' Sections-Project-Objects.dwg from the oracle's own typed
/// elements through the public writer gives records whose decode is the
/// oracle's — the stationing drifts (+23.15 / +2.36 / +11.15 on the
/// corner-only rebuild) are 0: the polylines, and with them the raw
/// ending stations, come back bit-exact.
#[test]
fn rt_align_the_oracle_fixed_arcs_rebuild_station_exact() {
    surface_engine();
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    let path = std::path::Path::new(&dir).join("Sections-Project-Objects.dwg");
    if !path.exists() {
        return;
    }
    let oracle = DwgReader::from_file(&path).unwrap().read().unwrap();
    let alignments: Vec<_> = oracle
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_ALIGNMENT" => Some(a.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(alignments.len(), 3);
    let mut doc = drawing();
    let mut inputs = Vec::new();
    for a in &alignments {
        let elements = a.alignment_elements().expect("the oracle elements decode");
        // The public API's natural expression of the oracle's records: the
        // vertices are the written lines' ends; the one curve spans the
        // segment between them (a free arc fitted between two lines that
        // do not share a vertex, or a fixed arc through its three points).
        let lines: Vec<(Vector2, Vector2)> = elements
            .iter()
            .filter_map(|e| match &e.kind {
                AlignmentElementKind::FixedLine { start, end } => Some((*start, *end)),
                _ => None,
            })
            .collect();
        let curves: Vec<AlignmentElementKind> = elements.iter().filter(|e| !matches!(e.kind, AlignmentElementKind::FixedLine { .. })).map(|e| e.kind.clone()).collect();
        assert!(lines.len() >= 2 && curves.len() == 1, "the oracle alignments are line - arc - line");
        let (v0, v1, v2, v3) = (lines[0].0, lines[0].1, lines[1].0, lines[1].1);
        let curve = match &curves[0] {
            AlignmentElementKind::FixedArc { mid, .. } => VertexCurve::FixedArc { mid: *mid },
            AlignmentElementKind::FreeArc { radius } => VertexCurve::FreeArc(*radius),
            other => panic!("unexpected oracle element {other:?}"),
        };
        let h = add_alignment_with_curves(&mut doc, "REBUILT", &[v0, v1, v2, v3], &[curve, VertexCurve::None], None).unwrap();
        inputs.push((h, station_chain(&elements), a.alignment_polylines()));
    }
    let back = roundtrip(&doc, "oracle_fixed_arcs");

    for (h, oracle_chain, oracle_run) in &inputs {
        let a = arch(&back, *h);
        // The same elements in station order, kinds and points bit-exact
        // (the crate's ids number the records lines-first, the oracle's by
        // creation order, so links are compared through the chain).
        assert_eq!(station_chain(&a.alignment_elements().unwrap()), *oracle_chain);
        // The gate: the solved geometry is the oracle's, bit-exact — the
        // rebuilt ending station (the polyline length) has no drift.
        let run = a.alignment_polylines();
        assert_eq!(run.len(), oracle_run.len(), "the run solves");
        for (r, o) in run.iter().zip(oracle_run.iter()) {
            assert_eq!(r.len(), o.len(), "same sample count");
            for (rp, op) in r.iter().zip(o.iter()) {
                assert_eq!(rp.x.to_bits(), op.x.to_bits(), "polyline x bit-exact");
                assert_eq!(rp.y.to_bits(), op.y.to_bits(), "polyline y bit-exact");
            }
        }
        let length = |run: &[Vec<Vector2>]| -> f64 { run[0].windows(2).map(|w| w[0].distance(&w[1])).sum() };
        assert_eq!(length(&run).to_bits(), length(oracle_run).to_bits(), "ending station bit-exact");
    }
}

/// 17. The alignment tail rebuild (live-equivalence Gap C): Align-4.dwg's
///     record ends in a best-fit arc and a floating spiral-spiral-curve,
///     which the stroked piece walk cannot solve — a rebuild through the
///     tangent-PI walk dropped them both (the built alignment ran 731.45
///     ft short) and seated the spiral group on a chord-fit PI 7.8048 ft
///     inside the true one. The replay rebuilds from the decoded elements
///     alone: the stored lines' own tangent intersections carry the free
///     arc and the spiral-curve-spiral, and the best-fit group is recorded
///     back as its regression form, so the application solves the replayed
///     tail the way it solves the drawing's own. The live oracle
///     (2026-11-28 capture, artifacts/2026-11-28T12-0x_live_equivalence):
///     Length 1995.7103622345194 over 7 entities — Line 0..261.51361024060316,
///     Arc ..507.46623162817593, Line ..723.8199033557896,
///     Spiral-Arc-Spiral ..773.8199033557896..903.7577637572404..953.7577637572404,
///     Line ..1235.8578690140675, Arc ..1610.3610314359485, Spiral-Spiral-Arc
///     ..1685.3610314359485..1760.3610314359485..1995.7103622345194.
#[test]
fn rt_align_the_best_fit_tail_rebuilds_live_station_exact() {
    surface_engine();
    let v = Vector2::new;
    // Align-4.dwg's decoded record (the #683 fixtures pin the same values
    // bit-exact): three stored lines, a free arc, a spiral-curve-spiral,
    // the best-fit arc (the fitted radius and the 16 COGO source points)
    // and the floating spiral-spiral-curve that ends the alignment.
    let l1 = (v(3962.8705786815417, 4070.972925193938), v(4365.482060113974, 4081.746269006765));
    let l2 = (v(4365.482060113974, 4081.746269006765), v(4537.852689511664, 3634.399490733277));
    let l3 = (v(4537.852689511664, 3634.399490733277), v(4951.441448928713, 3504.9547420662884));
    let head_radius = 199.99999999999943_f64;
    let scs = (50.0_f64, 200.0_f64, 50.0_f64);
    let regression = BestFitRegression {
        radius: 334.3905128049457,
        // The record's two unmapped runs, as the Align-4 decode reads
        // them (the 162-bit run's head holds raw doubles — the
        // second-to-last point's projection — so the runs carry data and
        // are replayed, not invented).
        before_radius: "0011111111111111111111111111111111010000111110010000001100100001000010100000100".into(),
        after_radius: "001100110010000100101010100010100001111010101010101101000100000010111001011110010011001111100001111001100101111010101100010000000011111111111111111111111111111111".into(),
        points: vec![
        BestFitPoint { point: v(4946.598537323272, 3531.644439264879), offset: -23.56675805666822, projection: v(4940.790223638506, 3508.8046586739692) },
        BestFitPoint { point: v(4934.870765300845, 3478.5644648740818), offset: 30.770312360118908, projection: v(4942.314243486424, 3508.4209006164824) },
        BestFitPoint { point: v(5000.698226307105, 3471.947815951843), offset: 27.2427440863583, projection: v(5002.393705140944, 3499.137748957991) },
        BestFitPoint { point: v(5009.635273216262, 3521.06086844726), offset: -22.27623200083906, projection: v(5008.6667866006765, 3498.805699478442) },
        BestFitPoint { point: v(5081.3586178035885, 3531.310284499762), offset: -27.264843314971642, projection: v(5086.521175616967, 3504.5386637454358) },
        BestFitPoint { point: v(5111.250079724353, 3491.7446655817866), offset: 17.923701752640568, projection: v(5106.770848386904, 3509.0996525061037) },
        BestFitPoint { point: v(5142.929386496836, 3549.6277016311487), offset: -26.87489732256637, projection: v(5153.392547101769, 3524.8732600851586) },
        BestFitPoint { point: v(5170.782832140915, 3510.0620827131734), offset: 20.561169965079102, projection: v(5162.2341292696765, 3528.7618524858776) },
        BestFitPoint { point: v(5200.83523719073, 3570.1432072539374), offset: -17.24196284769232, projection: v(5210.492216397139, 3555.8593689935747) },
        BestFitPoint { point: v(5235.28554383977, 3521.7852278521686), offset: 42.117400598987786, projection: v(5211.5615044789865, 3556.5853052892035) },
        BestFitPoint { point: v(5211.830017007164, 3603.114560697707), offset: -37.11684244457541, projection: v(5235.381283728206, 3574.4266219622423) },
        BestFitPoint { point: v(5258.741079278502, 3554.7565812959383), offset: 30.06796380529505, projection: v(5239.309248229843, 3577.701872522962) },
        BestFitPoint { point: v(5282.929598317104, 3581.1336562291317), offset: 27.318203903356732, projection: v(5263.313774964808, 3600.1469078899304) },
        BestFitPoint { point: v(5237.484503245506, 3633.887819131889), offset: -41.96328870089627, projection: v(5268.2336237871505, 3605.3324486298243) },
        BestFitPoint { point: v(5294.657361733406, 3628.0262498214843), offset: 5.6852902016229905, projection: v(5290.1192957240155, 3631.450936897859) },
        BestFitPoint { point: v(5267.536899689198, 3652.2052362632758), offset: -30.512997111212485, projection: v(5292.070810482214, 3634.063290008554) },
        ],
    };
    let tail = (75.0_f64, 75.0_f64, 200.0_f64, v(5581.933193457283, 3753.1142979150336));
    // The stored lines' tangent intersections (the free-curve writers'
    // own input).
    let pi = |a: (Vector2, Vector2), b: (Vector2, Vector2)| -> Vector2 {
        let d1 = a.1 - a.0;
        let d2 = b.1 - b.0;
        let den = d1.x * d2.y - d1.y * d2.x;
        let t = ((b.0.x - a.0.x) * d2.y - (b.0.y - a.0.y) * d2.x) / den;
        a.0 + d1 * t
    };
    let (pi1, pi2) = (pi(l1, l2), pi(l2, l3));
    // The fit's circle through three regression projections; the line
    // before meets it at the fit arc's start (the junction is the fit's
    // tangent foot to a hair): the crossing is the foot point, at most
    // sqrt(-disc) from either root.
    let (p0, pm, pf) = (regression.points[0].projection, regression.points[8].projection, regression.points[15].projection);
    let d = 2.0 * ((p0.x - pm.x) * (pm.y - pf.y) - (p0.y - pm.y) * (pm.x - pf.x));
    let (s0, sm, sf) = (p0.x * p0.x + p0.y * p0.y, pm.x * pm.x + pm.y * pm.y, pf.x * pf.x + pf.y * pf.y);
    let center = v((s0 * (pm.y - pf.y) + sm * (pf.y - p0.y) + sf * (p0.y - pm.y)) / d, (s0 * (pf.x - pm.x) + sm * (p0.x - pf.x) + sf * (pm.x - p0.x)) / d);
    assert!((center.distance(&p0) - regression.radius).abs() < 1e-6, "the projections carry the fitted radius");
    let along = l3.1 - l3.0;
    let u = along / along.length();
    let f = l3.0 - center;
    let b = 2.0 * f.dot(&u);
    let c = f.dot(&f) - regression.radius * regression.radius;
    let t = -b / 2.0 + 0.5 * (b * b - 4.0 * c).max(0.0).sqrt();
    let crossing = l3.0 + u * t;

    let mut doc = drawing();
    let vertices = [l1.0, pi1, pi2, l3.1, tail.3];
    let curves = [
        VertexCurve::Arc(head_radius),
        VertexCurve::SpiralCurveSpiral { spiral_in: scs.0, radius: scs.1, spiral_out: scs.2 },
        VertexCurve::BestFitArcTo { start: crossing, mid: pm, end: pf, spiral_out: tail.0, spiral_in: tail.1, curve_radius: tail.2 },
    ];
    let h = add_alignment_with_best_fit_regression(&mut doc, "REBUILT", &vertices, &curves, Some(&regression), None).expect("the replay rebuilds");
    let back = roundtrip(&doc, "best_fit_tail");
    let a = arch(&back, h);
    let elements = a.alignment_elements().expect("the rebuilt record decodes");
    // The rebuilt record is the oracle's: the same seven elements in
    // station order, the regression and the tail bit-exact.
    assert_eq!(elements.len(), 7);
    let chain = station_chain(&elements);
    assert_eq!(chain.len(), 7);
    use AlignmentElementKind as K;
    assert!(matches!(chain[0], K::FixedLine { .. }));
    assert!(matches!(chain[1], K::FreeArc { radius } if radius.to_bits() == head_radius.to_bits()));
    assert!(matches!(chain[2], K::FixedLine { .. }));
    assert!(matches!(chain[3], K::FreeSpiralCurveSpiral { spiral_in, radius, spiral_out, .. } if spiral_in == scs.0 && radius == scs.1 && spiral_out == scs.2));
    assert!(matches!(chain[4], K::FixedLine { .. }));
    let K::BestFitArc { radius, points, before_radius, after_radius } = &chain[5] else {
        panic!("the sixth record is the best-fit arc, got {:?}", chain[5]);
    };
    assert_eq!(*radius, regression.radius);
    assert_eq!(points, &regression.points);
    // The record's unmapped runs round-trip bit-exact: the replay writes
    // them from the decoded source, never as zeros.
    assert_eq!(before_radius, &regression.before_radius);
    assert_eq!(after_radius, &regression.after_radius);
    let K::FloatingSpiralSpiralCurve { spiral_out, spiral_in, radius, end, .. } = &chain[6] else {
        panic!("the last record is the tail, got {:?}", chain[6]);
    };
    assert_eq!((spiral_out.to_bits(), spiral_in.to_bits(), radius.to_bits()), (tail.0.to_bits(), tail.1.to_bits(), tail.2.to_bits()));
    assert_eq!(*end, tail.3);
    // The solved head (through the line before the group) against the live
    // oracle walk: the shared head stays exact. The line keeps its stored
    // end in the crate's own solve — exactly what the oracle file's read
    // gives (1265.3186683309943, the same value the source decode carries):
    // the tail's geometry is the application's own solve of the regression
    // record, which the live leg gates.
    let pieces = a.alignment_pieces_with_curvature();
    assert_eq!(pieces.len(), 7);
    let mut at = 0.0_f64;
    let mut bounds = Vec::new();
    for (_, _, pts) in &pieces {
        at += pts.windows(2).map(|w| w[0].distance(&w[1])).sum::<f64>();
        bounds.push(at);
    }
    let oracle_head = [261.51361024060316, 507.46623162817593, 723.8199033557896, 773.8199033557896, 903.7577637572404, 953.7577637572404, 1265.3186683309943];
    for (got, want) in bounds.iter().zip(oracle_head) {
        assert!((got - want).abs() < 5e-3, "station {got} vs live {want}");
    }
}

/// 18. The review refusals (#735): a best-fit group without its
///     regression writes the fixed-arc primitives alone — the form the
///     application cannot close — so it is refused; a regression outside
///     the reader's bounds (1..=4096 source points, a positive fitted
///     radius, both unmapped runs at their fixed widths) writes a record
///     the application cannot read back, so it is refused; and a fit
///     whose arc start leaves the line before it leaves the companion
///     path a gap, so it is refused.
#[test]
fn rt_align_the_best_fit_replay_refuses_the_unclosable_and_out_of_bounds_forms() {
    surface_engine();
    let v = Vector2::new;
    let regression = |radius: f64| BestFitRegression {
        radius,
        points: vec![BestFitPoint { point: v(0.0, 0.0), offset: 0.0, projection: v(0.0, 0.0) }],
        before_radius: "0".repeat(79),
        after_radius: "0".repeat(162),
    };
    let fit = VertexCurve::BestFitArcTo { start: v(0.0, 0.0), mid: v(1.0, 1.0), end: v(2.0, 0.0), spiral_out: 1.0, spiral_in: 1.0, curve_radius: 1.0 };
    let vertices = [v(0.0, 0.0), v(1.0, 0.0), v(2.0, 0.0), v(3.0, 0.0), v(4.0, 0.0)];
    let mut doc = drawing();
    // Without a regression: the unclosable primitive form (both public
    // entry points refuse).
    let err = add_alignment_with_curves(&mut doc, "NOFIT", &vertices, &[VertexCurve::None, VertexCurve::None, fit], None).unwrap_err();
    assert!(err.to_string().contains("regression"), "{err}");
    let err = add_alignment_of_kind(&mut doc, "NOFIT", &vertices, &[VertexCurve::None, VertexCurve::None, fit], AlignmentKind::Centerline, None).unwrap_err();
    assert!(err.to_string().contains("regression"), "{err}");
    // A regression whose fitted radius is not positive.
    for radius in [0.0, -334.4, f64::NAN] {
        let err = add_alignment_with_best_fit_regression(&mut doc, "BADR", &vertices, &[VertexCurve::None, VertexCurve::None, fit], Some(&regression(radius)), None).unwrap_err();
        assert!(err.to_string().contains("radius"), "{err}");
    }
    // A regression whose source-point count is outside 1..=4096.
    let mut few = regression(334.4);
    few.points.clear();
    let err = add_alignment_with_best_fit_regression(&mut doc, "NOPTS", &vertices, &[VertexCurve::None, VertexCurve::None, fit], Some(&few), None).unwrap_err();
    assert!(err.to_string().contains("1..=4096"), "{err}");
    let mut many = regression(334.4);
    many.points = (0..4097).map(|i| BestFitPoint { point: v(i as f64, 0.0), offset: 0.0, projection: v(i as f64, 0.0) }).collect();
    let err = add_alignment_with_best_fit_regression(&mut doc, "MANYPTS", &vertices, &[VertexCurve::None, VertexCurve::None, fit], Some(&many), None).unwrap_err();
    assert!(err.to_string().contains("1..=4096"), "{err}");
    // A regression without the record's carried runs (or with runs that
    // are not the record's fixed widths of bits).
    let mut bare = regression(334.4);
    bare.before_radius.clear();
    let err = add_alignment_with_best_fit_regression(&mut doc, "NORUNS", &vertices, &[VertexCurve::None, VertexCurve::None, fit], Some(&bare), None).unwrap_err();
    assert!(err.to_string().contains("79-bit and 162-bit runs"), "{err}");
    let mut stray = regression(334.4);
    stray.after_radius.replace_range(161..162, "2");
    let err = add_alignment_with_best_fit_regression(&mut doc, "STRAYRUN", &vertices, &[VertexCurve::None, VertexCurve::None, fit], Some(&stray), None).unwrap_err();
    assert!(err.to_string().contains("79-bit and 162-bit runs"), "{err}");
    // A fit whose arc start leaves the line before it (the companion
    // path's gap): the #17 replay with the start lifted off the line
    // (the same regression, the same stored lines — only the start
    // moves, and the rebuild is refused where #17 rebuilds).
    let l1 = (v(3962.8705786815417, 4070.972925193938), v(4365.482060113974, 4081.746269006765));
    let l2 = (v(4365.482060113974, 4081.746269006765), v(4537.852689511664, 3634.399490733277));
    let l3 = (v(4537.852689511664, 3634.399490733277), v(4951.441448928713, 3504.9547420662884));
    let pi = |a: (Vector2, Vector2), b: (Vector2, Vector2)| -> Vector2 {
        let d1 = a.1 - a.0;
        let d2 = b.1 - b.0;
        let den = d1.x * d2.y - d1.y * d2.x;
        let t = ((b.0.x - a.0.x) * d2.y - (b.0.y - a.0.y) * d2.x) / den;
        a.0 + d1 * t
    };
    let on_line = v(4923.325139046792, 3513.754566972648);
    let off = on_line + v(0.0, 5.0);
    let replay = |start: Vector2| {
        [VertexCurve::Arc(199.99999999999943), VertexCurve::SpiralCurveSpiral { spiral_in: 50.0, radius: 200.0, spiral_out: 50.0 }, VertexCurve::BestFitArcTo { start, mid: v(5106.770848386904, 3509.0996525061037), end: v(5292.070810482214, 3634.063290008554), spiral_out: 75.0, spiral_in: 75.0, curve_radius: 200.0 }]
    };
    let ends = [l1.0, pi(l1, l2), l3.0, l3.1, v(5581.933193457283, 3753.1142979150336)];
    add_alignment_with_best_fit_regression(&mut doc, "ONGAPLINE", &ends, &replay(on_line), Some(&regression(334.4)), None).expect("the start on the line before rebuilds");
    let err = add_alignment_with_best_fit_regression(&mut doc, "GAP", &ends, &replay(off), Some(&regression(334.4)), None).unwrap_err();
    assert!(err.to_string().contains("do not fit"), "{err}");
}
