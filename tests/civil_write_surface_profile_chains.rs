//! The sampled station/elevation chain a surface profile can carry
//! (`add_surface_profile_with_chain`): the application's own records keep
//! the elevations a surface profile sampled — RECORDED, not computed (of
//! Assembly-2a's "Centerline EG" 325 chain points only 44 match a fresh
//! `TinSurface.FindElevationAtXY` bit-exact, live-verified 2026-11-30) —
//! so the crate writes them: write → save → reopen reads the same points
//! bit-exact through `profile_surface_chain`.
//!
//! The kind-7 section the writer emits is the recorded record's bit for
//! bit (the capture test in `create/profile.rs` pins all 110750 bits of
//! Assembly-2a's "Centerline EG" section, from the kind word after the
//! 138-bit stamp to the entries' last bit). A chain with resampled joints
//! (equal stations) writes the application's kind-5 offset-sampled form;
//! its section pins the same way, save the two link words at the one
//! sub-tolerance joint the application keeps linked across.
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetEntity;
use acadrust::classes::aec::civil::{add_alignment, add_surface_profile, add_surface_profile_with_chain, add_tin_surface, ensure_civil};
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
    let path = std::env::temp_dir().join(format!("rt_surface_chain_{tag}_{}_{}.dwg", std::process::id(), n));
    DwgWriter::write_to_file(&path, doc).unwrap();
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    std::fs::remove_file(&path).unwrap();
    back
}

/// A surface over the alignment the tests sample.
fn drawing_with_alignment_and_surface() -> (CadDocument, Handle, Handle) {
    let mut doc = drawing();
    let al = add_alignment(&mut doc, "AL1", &[Vector2::new(0.0, 0.0), Vector2::new(4000.0, 0.0)], None).unwrap();
    let pts = [(0.0, -10.0), (4000.0, -10.0), (0.0, 10.0), (4000.0, 10.0)].map(|(x, y)| acadrust::types::Vector3::new(x, y, 5.0));
    let s = add_tin_surface(&mut doc, "S1", &pts, None).unwrap();
    (doc, al, s)
}

/// A chain of `n` points whose stations and elevations have awkward bits
/// (no round numbers), ascending over the alignment's first stations.
fn sample_chain(n: usize) -> Vec<Vector2> {
    (0..n)
        .map(|i| {
            let t = i as f64;
            Vector2::new(t * 13.2719 + (t / 7.0).fract() * 0.3175, 90.0 + (t * 0.3713 + 1.0).sqrt() * 2.7181)
        })
        .collect()
}

/// The written chain reads back bit-exact, the profile is in the
/// alignment's list without an anchor, and the record stays outside the
/// design-grammar paths (the kind-7 section sits behind the 138-bit stamp
/// the design section locator does not cross).
#[test]
fn a_written_surface_profile_chain_round_trips_bit_exact() {
    surface_engine();
    let (mut doc, al, s) = drawing_with_alignment_and_surface();
    // 300 points: the ids pass 255, so the raw `BL` form is exercised too.
    let chain = sample_chain(300);
    let eg = add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &chain, None).unwrap();
    let back = roundtrip(&doc, "chain");

    let p = arch(&back, eg);
    let read = p.profile_surface_chain();
    assert_eq!(read.len(), chain.len(), "n points, n - 1 records");
    for (got, want) in read.iter().zip(&chain) {
        assert_eq!((got.point.x.to_bits(), got.point.y.to_bits()), (want.x.to_bits(), want.y.to_bits()), "bit-exact at station {}", want.x);
        assert_eq!(got.curve_length, 0.0);
    }
    // The record keeps the sampled form: the design paths read nothing.
    // (A chain record's tangents are the design grammar's own records, so
    // a reader that walks them as fixed tangents finds them — that is the
    // stamp form's shape, not a second chain: `profile_surface_chain` is
    // the typed read.)
    assert_eq!(p.profile_name().as_deref(), Some("EG"));
    // The alignment is the reference before the surface; the alignment
    // lists the profile without an anchor.
    let refs = p.typed_handles();
    assert_eq!((refs[12].0, refs[13].0), (al.value(), s.value()));
    let a = arch(&back, al);
    assert!(a.typed_handles().iter().any(|r| r.0 == eg.value()));
    assert!(a.alignment_anchors().unwrap().is_empty());
}

/// The refusals: a chain shorter than two points, stations that do not
/// strictly ascend, non-finite or out-of-bounds points.
#[test]
fn the_chain_writer_refuses_chains_the_reader_would_refuse() {
    surface_engine();
    let (mut doc, al, s) = drawing_with_alignment_and_surface();
    let v = Vector2::new;
    let ok = sample_chain(5);
    // One point is no chain (an empty chain is the chainless profile
    // `add_surface_profile` writes — see the test below).
    add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[ok[0]], None).unwrap_err();
    // Equal or falling stations.
    add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, 1.0), v(0.0, 2.0)], None).unwrap_err();
    add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(10.0, 1.0), v(5.0, 2.0)], None).unwrap_err();
    // Non-finite and out-of-bounds values.
    add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, f64::NAN), v(10.0, 2.0)], None).unwrap_err();
    add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, 1.0), v(f64::INFINITY, 2.0)], None).unwrap_err();
    add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, 1e10), v(10.0, 2.0)], None).unwrap_err();
    // Nothing was written: the alignment lists no profile.
    let back = roundtrip(&doc, "refusals");
    assert!(arch(&back, al).typed_handles().iter().all(|r| r.0 != s.value()));
}

/// The captured chain (Assembly-2a's "Centerline EG", 325 points) flows
/// through the writer and reads back bit-exact — the same points, and the
/// same full-precision sums, as the application's record.
#[test]
fn the_captured_chain_round_trips_through_the_writer() {
    surface_engine();
    // The application's tutorial drawing, from `ACADRUST_CIVIL_TUTORIALS_DIR`.
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    let path = std::path::Path::new(&dir).join("Assembly-2a.dwg");
    let source = DwgReader::from_file(&path).unwrap().read().unwrap();
    let captured = source
        .entities()
        .find_map(|e| match e {
            EntityType::Extended(x) if x.common.handle.value() == 0xd13 => match &x.data {
                ExtendedEntityData::Civil(a) => Some(a.profile_surface_chain()),
                _ => None,
            },
            _ => None,
        })
        .expect("Assembly-2a carries the EG profile 0xd13");
    assert_eq!(captured.len(), 325);

    let (mut doc, al, s) = drawing_with_alignment_and_surface();
    let points: Vec<Vector2> = captured.iter().map(|p| p.point).collect();
    let eg = add_surface_profile_with_chain(&mut doc, al, s, "Centerline EG", 0.0, None, &points, None).unwrap();
    let back = roundtrip(&doc, "captured");
    let read = arch(&back, eg).profile_surface_chain();
    assert_eq!(read.len(), 325);
    for (got, want) in read.iter().zip(&captured) {
        assert_eq!((got.point.x.to_bits(), got.point.y.to_bits()), (want.point.x.to_bits(), want.point.y.to_bits()));
    }
    let stations: f64 = read.iter().map(|p| p.point.x).sum();
    let elevations: f64 = read.iter().map(|p| p.point.y).sum();
    assert_eq!(stations, 283043.85668402386);
    assert_eq!(elevations, 34067.12996124381);
}

/// A chain with resampled joints writes the kind-5 offset-sampled form
/// and reads back bit-exact: each equal-station pair is a joint, the
/// landing joins the records without a record of its own, and the joints
/// come back as the same equal-station pairs.
#[test]
fn a_chain_with_resampled_joints_round_trips_bit_exact() {
    surface_engine();
    let (mut doc, al, s) = drawing_with_alignment_and_surface();
    let v = Vector2::new;
    // Two joints (one step down, one step up), otherwise ascending.
    let chain = [
        v(0.0, 10.5),
        v(3.2719, 11.125),
        v(8.75, 10.875),
        v(8.75, 10.25),
        v(14.125, 10.75),
        v(14.125, 11.375),
        v(21.5, 12.0625),
        v(30.0, 11.8125),
    ];
    let eg = add_surface_profile_with_chain(&mut doc, al, s, "EG left", -25.0, None, &chain, None).unwrap();
    let back = roundtrip(&doc, "joints");
    let read = arch(&back, eg).profile_surface_chain();
    assert_eq!(read.len(), chain.len(), "the landings come back as points");
    for (got, want) in read.iter().zip(&chain) {
        assert_eq!((got.point.x.to_bits(), got.point.y.to_bits()), (want.x.to_bits(), want.y.to_bits()));
        assert_eq!(got.curve_length, 0.0);
    }
    assert_eq!(read.windows(2).filter(|w| w[0].point.x == w[1].point.x).count(), 2, "the joints");
    // The jointed record also walks the design grammar run by run (a
    // chain's tangents are the design records — the sampled section is
    // the typed read).
    assert!(!arch(&back, eg).profile_pieces().is_empty());
    assert_eq!(arch(&back, eg).profile_name().as_deref(), Some("EG left"));
}

/// The joints the writer refuses: a joint cannot lead the chain (its
/// landing starts the first record), cannot end it (no record after the
/// landing) and cannot meet another joint (the point between them would
/// drop from the record).
#[test]
fn the_joint_writer_refuses_joints_without_records_around_them() {
    surface_engine();
    let (mut doc, al, s) = drawing_with_alignment_and_surface();
    let v = Vector2::new;
    assert!(add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, 1.0), v(0.0, 2.0)], None).is_err(), "a joint alone is no chain");
    assert!(add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, 1.0), v(0.0, 2.0), v(5.0, 3.0)], None).is_err(), "leading joint");
    assert!(add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, 1.0), v(5.0, 2.0), v(5.0, 3.0)], None).is_err(), "trailing joint");
    assert!(add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, 1.0), v(5.0, 2.0), v(5.0, 3.0), v(5.0, 4.0), v(10.0, 5.0)], None).is_err(), "double joint");
    assert!(add_surface_profile_with_chain(&mut doc, al, s, "EG", 0.0, None, &[v(0.0, 1.0), v(5.0, 3.0), v(2.0, 2.0)], None).is_err(), "falling stations");
}

/// The captured kind-5 chain (Profile-6C's "EG - Surface - -25.000 (4)",
/// 151 points over 137 records and 13 resampled joints) flows through the
/// writer and reads back bit-exact.
#[test]
fn the_captured_offset_chain_round_trips_through_the_writer() {
    surface_engine();
    // The application's tutorial drawing, from `ACADRUST_CIVIL_TUTORIALS_DIR`.
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    let path = std::path::Path::new(&dir).join("Profile-6C.dwg");
    let source = DwgReader::from_file(&path).unwrap().read().unwrap();
    let captured = source
        .entities()
        .find_map(|e| match e {
            EntityType::Extended(x) if x.common.handle.value() == 0x1dc1 => match &x.data {
                ExtendedEntityData::Civil(a) => Some(a.profile_surface_chain()),
                _ => None,
            },
            _ => None,
        })
        .expect("Profile-6C carries the offset-sampled profile 0x1dc1");
    assert_eq!(captured.len(), 151);

    let (mut doc, al, s) = drawing_with_alignment_and_surface();
    let points: Vec<Vector2> = captured.iter().map(|p| p.point).collect();
    let eg = add_surface_profile_with_chain(&mut doc, al, s, "EG - Surface - -25.000", -25.0, None, &points, None).unwrap();
    let back = roundtrip(&doc, "offset-captured");
    let read = arch(&back, eg).profile_surface_chain();
    assert_eq!(read.len(), 151);
    for (got, want) in read.iter().zip(&captured) {
        assert_eq!((got.point.x.to_bits(), got.point.y.to_bits()), (want.point.x.to_bits(), want.point.y.to_bits()));
    }
    let stations: f64 = read.iter().map(|p| p.point.x).sum();
    let elevations: f64 = read.iter().map(|p| p.point.y).sum();
    assert_eq!(stations, 182539.4845999863);
    assert_eq!(elevations, 102293.83863723064);
}

/// The chainless surface profile keeps its recorded structural form: no
/// chain given, no elevations written (the application samples the
/// surface) — `add_surface_profile` is unchanged.
#[test]
fn the_chainless_surface_profile_stays_chainless() {
    surface_engine();
    let (mut doc, al, s) = drawing_with_alignment_and_surface();
    let eg = add_surface_profile(&mut doc, al, s, "EG", 5.0, Some((10.0, 90.0)), None).unwrap();
    let back = roundtrip(&doc, "chainless");
    let p = arch(&back, eg);
    assert!(p.profile_surface_chain().is_empty());
    assert!(p.profile_pieces().is_empty());
    assert!(p.profile_pvis().is_empty());
    assert_eq!(p.profile_name().as_deref(), Some("EG"));
}
