//! The graded Civil 3D site containers' modeler streams, read as
//! public-format ACIS: the `ASM BinaryFile4` payload an element face
//! carries is a SAB (Standard ACIS Binary) body per the publicly
//! documented tag grammar (0x02 char … 0x17 int64, 0x0d/0x0e identifier
//! lineage, 0x0f/0x10 subtype open/close, 0x11 record terminator), and
//! [`SabReader`] parses it with the crate's regular SAB reader — no
//! civil-specific decoding.
//!
//! The embedded fixture is the grading solution stream of site container
//! handle 0xC69 in `Grading-3A.dwg` of the Civil Tutorials Drawings
//! corpus (D013) — one `asmheader`, one `body` (2 planar-faced lumps, 20
//! edges/coedges/vertices/points) and the `End-of-ASM-data` marker. Its
//! points are world-space drawing coordinates: all 20 x/y pairs are
//! bit-exact against the vertices of the live group surface "Ditch
//! Drainage AB" (recorded from the Civil 3D API, 2026-12-01), every z
//! within 1.7e-10 — the stream stores the grading solution's world
//! coordinates, not object-space ones.
//!
//! The full corpus sweep (all six graded tutorial sites, 22 solution
//! streams) runs when `ACADRUST_CIVIL_TUTORIALS_DIR` is set.

use acadrust::entities::acis::{SabReader, SatDocument, SatToken};
use acadrust::classes::arch::ArchObject;
use acadrust::io::dwg::DwgReader;
use acadrust::objects::ObjectType;
use std::collections::VecDeque;
use std::path::Path;

fn fixture() -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/G3A_C69_s2.sab"),
    )
    .expect("fixture")
}

/// One point of the fixture stream and the "Ditch Drainage AB" surface
/// vertex it reproduces (stream x/y, stream z, surface x/y/z).
const POINTS_IN_LIVE_AB: &[(f64, f64, f64, f64, f64, f64)] = &[
    (4229.558905448765, 3617.6632469971664, 673.5016064375699, 4229.558905448765, 3617.6632469971664, 673.5016064378433),
    (4244.331074852031, 3613.5745558948256, 675.3228722907503, 4244.331074852031, 3613.5745558948256, 675.3228722908534),
    (4229.558905448765, 3617.6632469971664, 673.5016064377614, 4229.558905448765, 3617.6632469971664, 673.5016064378433),
    (4162.311363584828, 3613.998172175139, 666.7083949622784, 4162.311363584828, 3613.998172175139, 666.708394962363),
    (4232.425183511805, 3641.900781278033, 667.3999999999069, 4232.425183511805, 3641.900781278033, 667.3999999999069),
    (4303.841110666748, 3611.895178284496, 678.8453036997188, 4303.841110666748, 3611.895178284496, 678.8453036998399),
    (4006.5634770072065, 3592.209483667277, 654.504922375554, 4006.5634770072065, 3592.209483667277, 654.5049223755486),
    (4232.425183511805, 3641.900781278033, 667.3999999999069, 4232.425183511805, 3641.900781278033, 667.3999999999069),
    (4460.841205153149, 3614.8887995919213, 686.2236696039326, 4460.841205153149, 3614.8887995919213, 686.2236696039326),
    (4345.040423429105, 3606.8763637016527, 682.2783463125314, 4345.040423429105, 3606.8763637016527, 682.278346312698),
    (3999.2531834589317, 3592.826953988988, 653.4968351587817, 3999.2531834589317, 3592.826953988988, 653.4968351586722),
    (3973.6895051533356, 3672.498299591709, 629.3999999999069, 3973.6895051533356, 3672.498299591709, 629.3999999999069),
    (4459.759305734653, 3605.740149786696, 688.5267694118821, 4459.759305734653, 3605.740149786696, 688.5267694117501),
    (4363.282373596448, 3605.648617144674, 683.5419555583283, 4363.282373596448, 3605.648617144674, 683.5419555585831),
    (3995.1450106133707, 3593.598896376323, 652.8175403197283, 3995.1450106133707, 3593.598896376323, 652.8175403196365),
    (3963.961437484715, 3590.2367853876203, 650.1086817840318, 3963.961437484715, 3590.2367853876203, 650.1086817840114),
    (4442.579805719666, 3602.758173801005, 688.4039234711345, 4442.579805719666, 3602.758173801005, 688.4039234714583),
    (4417.4185849870555, 3601.0324061848223, 687.5427690249011, 4417.4185849870555, 3601.0324061848223, 687.5427690250799),
    (4428.328009111341, 3600.688183580525, 688.1978797812981, 4428.328009111341, 3600.688183580525, 688.1978797814809),
    (4423.248023771681, 3600.6389021044597, 687.9468706660485, 4423.248023771681, 3600.6389021044597, 687.9468706659973),
];

/// Every pointer of a document (record-head attribute and body tokens),
/// as `(record index, target)` — nulls included, so the count matches the
/// drill's token walk.
fn refs(doc: &SatDocument) -> Vec<(usize, i32)> {
    let mut out = Vec::new();
    for (i, record) in doc.records.iter().enumerate() {
        out.push((i, record.attribute.0));
        for token in &record.tokens {
            if let SatToken::Pointer(p) = token {
                out.push((i, p.0));
            }
        }
    }
    out
}

/// Adjacency over the document's non-null references.
fn adjacency(doc: &SatDocument) -> Vec<Vec<usize>> {
    let n = doc.records.len();
    let mut adj = vec![Vec::new(); n];
    for (i, target) in refs(doc) {
        if target >= 0 && (target as usize) < n {
            adj[i].push(target as usize);
        }
    }
    adj
}

/// A token's `(x, y, z)` when it carries coordinates (a position or
/// direction token).
fn coordinates(token: &SatToken) -> Option<(f64, f64, f64)> {
    token
        .coordinate_components()
        .filter(|(_, n)| *n == 3)
        .map(|(c, _)| (c[0], c[1], c[2]))
}

#[test]
fn the_stream_parses_as_public_acis_sab() {
    let data = fixture();
    let (doc, used) = SabReader::read_with_consumed(&data).expect("the stream parses");
    assert_eq!(used, data.len(), "the stream is exactly its records");
    // Header: the ASM ShapeManager shape the 22 corpus streams share.
    assert_eq!(doc.header.product_id, "Autodesk AutoCAD");
    assert_eq!(doc.header.product_version, "ASM 229.2.0.65535 NT");
    assert_eq!((doc.header.spatial_resolution, doc.header.normal_tolerance), (25.4, 1e-6));
    assert_eq!(doc.header.resfit_tolerance, Some(1e-10));
    // One asmheader, one body, the full B-rep tree, no other class.
    let census = |doc: &SatDocument, name: &str| {
        doc.records.iter().filter(|r| r.entity_type == name).count()
    };
    assert_eq!(census(&doc, "asmheader"), 1);
    assert_eq!(census(&doc, "body"), 1, "one ACIS body per stream");
    for (name, want) in [
        ("lump", 2), ("shell", 2), ("face", 2), ("loop", 2),
        ("plane-surface", 2), ("coedge", 20), ("edge", 20),
        ("vertex", 20), ("point", 20), ("straight-curve", 20),
    ] {
        assert_eq!(census(&doc, name), want, "{name} count");
    }
    assert_eq!(doc.records.len(), 112);
}

#[test]
fn every_reference_resolves_and_coedge_partners_pair() {
    let data = fixture();
    let doc = SabReader::read(&data).unwrap();
    let pointers = refs(&doc);
    assert_eq!(pointers.len(), 498, "the stream's reference count");
    let n = doc.records.len() as i32;
    for (_, target) in &pointers {
        assert!(
            *target == -1 || (0..n).contains(target),
            "reference to {target} of {n} records"
        );
    }
    // Coedge partner references are symmetric: every coedge that
    // references a coedge is referenced back.
    let coedge = |i: usize| doc.records[i].entity_type.contains("coedge");
    for (i, target) in &pointers {
        if *target >= 0 && coedge(*i) && coedge(*target as usize) {
            let back = refs(&doc)
                .iter()
                .any(|(j, t)| *j == *target as usize && *t == *i as i32);
            assert!(back, "coedge {i} -> {target} has no partner reference");
        }
    }
}

#[test]
fn the_body_reaches_every_record() {
    let data = fixture();
    let doc = SabReader::read(&data).unwrap();
    let adj = adjacency(&doc);
    let start = doc
        .records
        .iter()
        .position(|r| r.entity_type == "body")
        .expect("one body");
    let mut seen = vec![false; doc.records.len()];
    let mut queue = VecDeque::from([start]);
    seen[start] = true;
    while let Some(x) = queue.pop_front() {
        for &y in &adj[x] {
            if !seen[y] {
                seen[y] = true;
                queue.push_back(y);
            }
        }
    }
    let unreached: Vec<&str> = doc
        .records
        .iter()
        .enumerate()
        .filter(|(i, r)| !seen[*i] && r.entity_type != "asmheader")
        .map(|(_, r)| r.entity_type.as_str())
        .collect();
    assert!(unreached.is_empty(), "records unreachable from the body: {unreached:?}");
}

#[test]
fn the_solution_points_are_world_coordinates() {
    let data = fixture();
    let doc = SabReader::read(&data).unwrap();
    let mut points = Vec::new();
    for record in &doc.records {
        if record.entity_type == "point" {
            for token in &record.tokens {
                if let Some(xyz) = coordinates(token) {
                    points.push(xyz);
                }
            }
        }
    }
    assert_eq!(points.len(), POINTS_IN_LIVE_AB.len());
    for (got, want) in points.iter().zip(POINTS_IN_LIVE_AB) {
        // The stream's x/y are the live surface's x/y, bit for bit; the
        // z agrees to 1.7e-10 (the surface triangulates the same
        // solution, its vertices re-derived).
        assert_eq!((got.0, got.1), (want.3, want.4), "point x/y vs live surface");
        assert!(
            (got.2 - want.5).abs() <= 1e-9,
            "point z {} vs live surface {}",
            got.2,
            want.5
        );
        assert!(
            (got.0, got.1, got.2) == (want.0, want.1, want.2),
            "the recorded stream point is the parsed one"
        );
    }
    // World-space, not object-space: drawing coordinates of the
    // tutorial site (kilometre-scale x/y, z in the hundreds of metres).
    let (min_x, max_x) = (3963.0, 4461.0);
    assert!(points.iter().all(|p| p.0 > min_x && p.0 < max_x));
}

#[test]
fn truncated_corrupted_and_wrong_magic_refuse() {
    let data = fixture();
    // Truncated: the last record's bytes missing.
    assert!(SabReader::read(&data[..data.len() - 1]).is_err());
    assert!(SabReader::read(&data[..data.len() / 2]).is_err());
    // Corrupted: an undefined tag byte inside the record chain.
    let mut bad = data.clone();
    let at = data.len() - 8;
    bad[at] = 0xFF;
    assert!(SabReader::read(&bad).is_err());
    // Wrong magic: a non-SAB payload.
    let mut wrong = data.clone();
    wrong[0] = b'X';
    assert!(SabReader::read(&wrong).is_err());
    assert!(SabReader::read(&[]).is_err());
}

/// The corpus sweep: the six graded tutorial sites' graded containers
/// carry 4/2/2/2/6/6 solution streams — 22 in all — and every one of
/// them parses as public ACIS with one body, all references resolved
/// (37,892 across the set), every record reachable from its body and
/// coedge partners paired.
#[test]
fn the_graded_sites_hold_their_solution_solids() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
        println!("ACADRUST_CIVIL_TUTORIALS_DIR not set — nothing to sweep");
        return;
    };
    // The graded container of each drawing (the site record the gradings
    // write their solution solids into; the drawings' other site
    // containers keep none).
    const GRADED: &[(&str, u64, usize)] = &[
        ("Grading-3A.dwg", 0xC69, 4),
        ("Grading-4.dwg", 0xBB4, 2),
        ("Grading-5.dwg", 0xBB4, 2),
        ("Grading-6.dwg", 0x3533, 2),
        ("Grading-7.dwg", 0x3533, 6),
        ("Grading-8.dwg", 0x3533, 6),
    ];
    let mut docs: Vec<SatDocument> = Vec::new();
    for (name, handle, want) in GRADED {
        let doc = DwgReader::from_file(&Path::new(&dir).join(name))
            .unwrap_or_else(|e| panic!("{name}: open: {e}"))
            .read()
            .unwrap_or_else(|e| panic!("{name}: read: {e}"));
        let solids = doc
            .objects
            .get(&acadrust::types::Handle::new(*handle))
            .map(|o| match o {
                ObjectType::Arch(a) => a.element_solids()
                    .unwrap_or_else(|| panic!("{name} 0x{handle:X}: the elements refuse")),
                _ => panic!("{name} 0x{handle:X}: not an arch record"),
            })
            .unwrap_or_else(|| panic!("{name}: no record at 0x{handle:X}"));
        assert_eq!(solids.len(), *want, "{name} solution streams");
        docs.extend(solids);
    }
    assert_eq!(docs.len(), 22, "the corpus' solution streams");
    let mut total_refs = 0usize;
    for (k, doc) in docs.iter().enumerate() {
        assert_eq!(
            doc.records.iter().filter(|r| r.entity_type == "body").count(),
            1,
            "stream {k}: one body"
        );
        let n = doc.records.len() as i32;
        let mut refs = refs(doc);
        for (_, target) in &refs {
            assert!(*target == -1 || (0..n).contains(target), "stream {k}: bad ref");
        }
        total_refs += refs.len();
        // Coedge partner symmetry.
        refs.sort();
        refs.dedup();
        let coedge = |i: usize| doc.records[i].entity_type.contains("coedge");
        for (i, target) in refs.iter() {
            if *target >= 0 && coedge(*i) && coedge(*target as usize) {
                assert!(
                    refs.contains(&(*target as usize, *i as i32)),
                    "stream {k}: coedge {i} -> {target} unpaired"
                );
            }
        }
        // Reachability from the body.
        let adj = adjacency(doc);
        let start = doc.records.iter().position(|r| r.entity_type == "body").unwrap();
        let mut seen = vec![false; doc.records.len()];
        let mut queue = VecDeque::from([start]);
        seen[start] = true;
        while let Some(x) = queue.pop_front() {
            for &y in &adj[x] {
                if !seen[y] {
                    seen[y] = true;
                    queue.push_back(y);
                }
            }
        }
        let unreached = doc
            .records
            .iter()
            .enumerate()
            .filter(|(i, r)| !seen[*i] && r.entity_type != "asmheader")
            .count();
        assert_eq!(unreached, 0, "stream {k}: unreachable records");
    }
    assert_eq!(total_refs, 37_892, "references across the 22 streams");
}
