//! The curve cache a survey figure's class-739 satellite record keeps.
//!
//! Oracles:
//! - the seven cached values: the fixture record is the captured
//!   `AECC_FEATURE_STYLE` satellite of the `CURVED-CAPTURE-1` figure
//!   (handle 0x2654) of the 2026-11-27 svfig capture drawing, read
//!   DB-detached on 2026-11-29 (wall-reopen round): the class body is the
//!   227-byte record's, byte-identical, and the vertices/bulge are the
//!   live application's `BaseCurve` PIs and `Bulge` to the last bit. The
//!   record is hand-transcribed here as a hex literal (its bytes only);
//!   no vendor file content ships in this repository. The tutorial
//!   corpus holds no curved satellite (the census below), so no public
//!   curved capture exists — the grammar itself is corpus-validated on
//!   the 255 public straight caches instead.
//! - the derived arc: the live `Radius` 29.451493850172728 and center
//!   (5271.672146619329, 5909.782874211079), re-derived from v1, v2 and
//!   the bulge within the shared solved-point tolerance (the derived
//!   values are recomputed here, not stored).
//! - the corpus census: the tutorial corpus's 1405 class-739 records —
//!   the 271 figure-linked satellites decode 255 (Survey-2B/3/5A, 85
//!   each) and refuse 16 (Survey-4D/5B's described-dialect satellites,
//!   whose close lacks the tail word); the 1134 site containers and
//!   other class-739 records refuse the head gates.

use acadrust::classes::arch::ArchObject;
use acadrust::classes::civil::SvFigureCurveCache;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::types::{DxfVersion, Handle, Vector3};
use std::path::Path;

/// Handle of the satellite record (0x2653) and of the figure it caches
/// (0x2654), as captured.
const SATELLITE_HANDLE: u64 = 0x2653;
const FIGURE_HANDLE: u64 = 0x2654;
const SATELLITE_OWNER: u64 = 0x2652;

/// The captured record's merged class data (227 bytes) and handle-stream
/// bit count (553): the `CURVED-CAPTURE-1` satellite of the svfig capture
/// drawing (2026-11-27; read DB-detached 2026-11-29), byte-identical.
const CURVE_RECORD_HEX: &str = "7cc08994ea2f812a481d2032030020001008220680800e019559c356880003e39056286dba049020001382efae3ad10000381575e731b7409206000936c82a51da2000164fd5d79f56c8129024064043100010040e8120800004050140901048203c05024050205461dfb6d56fbafe80208000040d0140aa903409014050e40501405024090e4050340512405014050140501405014050140501aaa8080300844ca880844ca480844ca4844caaa4105aa41064a4106ca4106ea41070a41068a41074a4106aa41042a4105ea41076a41062a41078a41060a4105ca41072a41066a4107b";

/// A sibling satellite of the same capture: the 242-byte straight cache of
/// figure 0x1E28 (the family's other form — same grammar; two shallow
/// arcs at the first two vertices).
const STRAIGHT_RECORD_HEX: &str = "7cc08789ea2f812a481d203203002000100822068080059a21fff5f6a80006373dd7fab5aa011c5b8892a1badc8090200051b9922f72d500008c48459047b540303b3bf0cf7f9b901206006a6ae348e3daa0001c4a81410a76a803e404113e5f6b72029024064043008010040e40432000f0140501404620f6f122a66b5bf901008003c05034050103ab96839499ad6fe4090240aaa902405014050640501912405014050140501405014050140501aaa8080300843c5080843c4c80a4105aa41064a4106ca4106ea41070a41068a41074a4106aa41042a4105ea41076a41062a41078a41060a4105ca41072a41066a4107b";
const STRAIGHT_HANDLE: u64 = 0x1E27;

fn satellite(hex: &str, handle: u64, handle_bits: i64) -> ArchObject {
    let raw: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    assert_eq!(hex.len() / 2, raw.len());
    let mut o = ArchObject::new("AECC_FEATURE_STYLE", Handle::new(handle), Handle::new(SATELLITE_OWNER));
    o.raw_dwg_data = Some(raw);
    o.raw_dwg_handle_bits = handle_bits;
    o.raw_dwg_version = Some(DxfVersion::AC1032);
    o
}

/// Whether two solved points are the same point, within `1e-9` of the
/// coordinate magnitude — the shared solved-point tolerance
/// (`alignment::same_solved_point`, user ruling 2026-11-25).
fn same_solved_point(a: Vector3, b: Vector3) -> bool {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt() <= 1e-9 * (1.0 + a.x.abs().max(a.y.abs()))
}

/// The curve-cache record decodes to the seven live values, bit for bit,
/// plus the closed edge's closing copy of the first vertex.
#[test]
fn curve_cache_seven_values_bit_exact() {
    let o = satellite(CURVE_RECORD_HEX, SATELLITE_HANDLE, 553);
    let cache = o.svfigure_curve_cache().expect("the curve cache decodes");
    assert_eq!(cache.figure, FIGURE_HANDLE);
    assert_eq!(cache.vertices.len(), 4);
    let v: Vec<(f64, f64)> = cache.vertices.iter().map(|p| (p.x, p.y)).collect();
    assert_eq!(
        v,
        vec![
            (5146.807282235473, 5901.769690661691),
            (5262.920835495926, 5937.904130293056),
            (5283.330328766722, 5882.737037580926),
            (5146.807282235473, 5901.769690661691),
        ]
    );
    assert_eq!(cache.bulges, vec![0.0, -0.9486951482765585, 0.0, 0.0]);
}

/// The arc the cache describes re-derives the live application's `Radius`
/// and center within the shared solved-point tolerance — the semantic
/// gate. The derivation is the standard bulge arc: radius
/// `chord·(1+b²)/(4·|b|)`, the center on the bulge's side of the chord.
#[test]
fn curve_cache_derived_arc_matches_the_live_values() {
    let o = satellite(CURVE_RECORD_HEX, SATELLITE_HANDLE, 553);
    let SvFigureCurveCache { vertices, bulges, .. } = o.svfigure_curve_cache().unwrap();
    let (v1, v2) = (vertices[1], vertices[2]);
    let bulge = bulges[1];
    let dx = v2.x - v1.x;
    let dy = v2.y - v1.y;
    let chord = (dx * dx + dy * dy).sqrt();
    let radius = chord * (1.0 + bulge * bulge) / (4.0 * bulge.abs());
    let (mx, my) = ((v1.x + v2.x) / 2.0, (v1.y + v2.y) / 2.0);
    let half = (radius * radius - chord * chord / 4.0).sqrt();
    // the bulge is negative: the center sits right of the v1→v2 chord
    let (nx, ny) = (dy / chord, -dx / chord);
    let (cx, cy) = (mx + nx * half, my + ny * half);
    let scale = 1.0 + cx.abs().max(cy.abs()).max(radius);
    assert!((radius - 29.451493850172728).abs() <= 1e-9 * scale);
    assert!((cx - 5271.672146619329).abs() <= 1e-9 * scale);
    assert!((cy - 5909.782874211079).abs() <= 1e-9 * scale);
}

/// The family's straight sibling (same grammar) decodes through the same
/// read: three vertices, its two recorded arc bulges exact.
#[test]
fn straight_sibling_decodes() {
    let straight = satellite(STRAIGHT_RECORD_HEX, STRAIGHT_HANDLE, 505);
    let cache = straight.svfigure_curve_cache().expect("the straight cache decodes");
    assert_eq!(cache.vertices.len(), 3);
    assert_eq!(
        cache.bulges,
        vec![-0.08359015417141571, -0.08359253740734848, 0.0]
    );
    assert_eq!(cache.vertices[0].z, 246.91605079952245);
}

/// Corruptions and other classes refuse: a flipped container-head word, a
/// flipped node-count byte (node_list's bounds then refuse), a truncated
/// record, and a non-satellite class. The tail after the face list is NOT
/// gated (review finding, second round): flipping it still decodes, the
/// container grammar simply does not read it.
#[test]
fn other_forms_and_corruptions_read_none() {
    // a flipped container-head byte (inside the BL 0x80000001 gate:
    // record byte 13)
    let mut flipped = satellite(CURVE_RECORD_HEX, SATELLITE_HANDLE, 553);
    flipped.raw_dwg_data.as_mut().unwrap()[13] ^= 0x08;
    assert!(flipped.svfigure_curve_cache().is_none());

    // a flipped node-count byte (node_list's count: class body bits
    // 109..119, record byte 19) — the count no longer matches the nodes
    let mut flipped_count = satellite(CURVE_RECORD_HEX, SATELLITE_HANDLE, 553);
    flipped_count.raw_dwg_data.as_mut().unwrap()[19] ^= 0x40;
    assert!(flipped_count.svfigure_curve_cache().is_none());

    // the tail is not gated: a flipped byte behind the face list still
    // decodes to the same cache
    let mut flipped_tail = satellite(CURVE_RECORD_HEX, SATELLITE_HANDLE, 553);
    flipped_tail.raw_dwg_data.as_mut().unwrap()[154] ^= 0x04;
    assert_eq!(
        flipped_tail.svfigure_curve_cache().as_ref(),
        satellite(CURVE_RECORD_HEX, SATELLITE_HANDLE, 553)
            .svfigure_curve_cache()
            .as_ref()
    );

    // a record truncated into the edge area: the container walk fails
    let short = satellite(
        &CURVE_RECORD_HEX[..CURVE_RECORD_HEX.len() - 200],
        SATELLITE_HANDLE,
        553,
    );
    assert!(short.svfigure_curve_cache().is_none());

    // a non-satellite class is gated before any parse
    let mut other = satellite(CURVE_RECORD_HEX, SATELLITE_HANDLE, 553);
    other.dxf_name = "AECC_SITE_PARCEL_STYLE".into();
    assert!(other.svfigure_curve_cache().is_none());
}

/// The tutorial corpus's class-739 census: the class-739 totals do not
/// drift, and through the container read every figure-linked satellite of
/// the survey drawings decodes — Survey-2B/3/5A's 85 each and, as the
/// review predicted, the 8+8 Survey-4D/5B described-dialect satellites
/// too (the old tail gate was the only thing refusing them). The decoded
/// vertex runs are the figures' own traverse caches: elementwise at the
/// shared solved-point tolerance, or the traverse's prefix when the edge
/// closes it — except the recorded recompute set (the doubled-PI figure
/// 0x1D13/0x1E20 and the 0x1DB0/0x1EBA twins, whose closure vertex the
/// application recomputes at ~1e-5), which compare by run length only.
#[test]
fn corpus_class739_census() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    // (file, class-739 total, decoded-linked) — the recorded census
    let expect = [
        ("Survey-2B.dwg", 87usize, 85usize),
        ("Survey-3.dwg", 164, 85),
        ("Survey-5A.dwg", 164, 85),
        ("Survey-4D.dwg", 160, 8),
        ("Survey-5B.dwg", 160, 8),
    ];
    let (mut strict, mut closure, mut recompute) = (0usize, 0usize, 0usize);
    for (file, total, decoded_linked) in expect {
        let path = Path::new(&dir).join(file);
        if !path.exists() {
            continue;
        }
        let doc = acadrust::io::dwg::DwgReader::from_file(&path).unwrap().read().unwrap();
        // the figures' own traverse caches, by handle
        let mut figures: Vec<(u64, Vec<Vector3>)> = Vec::new();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Arch(a) = &x.data else { continue };
            if a.dxf_name.eq_ignore_ascii_case("AECC_SVFIGURE") {
                if let Some(g) = a.survey_figure_geometry() {
                    figures.push((x.common.handle.value(), g.vertices));
                }
            }
        }
        let figure_handles: Vec<u64> = figures.iter().map(|(h, _)| *h).collect();
        let (mut class739, mut got_decoded_linked) = (0usize, 0usize);
        for o in doc.objects.values() {
            let acadrust::objects::ObjectType::Arch(a) = o else { continue };
            if !a.dxf_name.eq_ignore_ascii_case("AECC_FEATURE_STYLE") {
                continue;
            }
            class739 += 1;
            let linked = a
                .decode()
                .handles
                .first()
                .is_some_and(|h| figure_handles.contains(h));
            let Some(cache) = a.svfigure_curve_cache() else {
                assert!(!linked, "{file}: a linked satellite refuses");
                continue;
            };
            assert!(linked, "{file}: decoded an unlinked satellite here");
            got_decoded_linked += 1;
            assert_eq!(cache.vertices.len(), cache.bulges.len(), "{file}: bulge per vertex");
            assert!(cache.bulges.iter().all(|b| b.is_finite()), "{file}: finite bulges");
            let (_, traverse) =
                figures.iter().find(|(h, _)| *h == cache.figure).expect("{file}: missing figure");
            let run = cache.vertices.len();
            // the recorded recompute set compares by run length only
            let recompute_set = matches!(a.handle.value(), 0x1D13 | 0x1E20 | 0x1DB0 | 0x1EBA);
            if recompute_set {
                assert!(
                    run == traverse.len() || run == traverse.len() + 2,
                    "{file}: recompute-set run {run} vs traverse {}",
                    traverse.len()
                );
                recompute += 1;
                continue;
            }
            assert!(
                run == traverse.len() || run == traverse.len() + 1,
                "{file}: run {run} vs traverse {}",
                traverse.len()
            );
            let prefix_ok = cache.vertices[..traverse.len().min(run)]
                .iter()
                .zip(traverse)
                .all(|(v, t)| same_solved_point(*v, *t));
            assert!(prefix_ok, "{file}: run disagrees with the traverse");
            if run == traverse.len() {
                strict += 1;
            } else {
                closure += 1;
            }
        }
        assert_eq!(class739, total, "{file}: class-739 census drift");
        assert_eq!(got_decoded_linked, decoded_linked, "{file}: decode census drift");
    }
    assert_eq!(strict, 239, "elementwise agreement drift");
    assert_eq!(closure, 26, "closure-prefix agreement drift");
    assert_eq!(recompute, 6, "recompute-set drift");
}
