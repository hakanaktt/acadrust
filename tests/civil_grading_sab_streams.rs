//! The graded Civil 3D site containers' modeler streams, read as
//! public-format ACIS: the `ASM BinaryFile4` payload an element face
//! carries is a SAB (Standard ACIS Binary) body per the publicly
//! documented tag grammar (0x02 char … 0x17 int64, 0x0d/0x0e identifier
//! lineage, 0x0f/0x10 subtype open/close, 0x11 record terminator), and
//! [`SabReader`] parses it with the crate's regular SAB reader — no
//! civil-specific decoding.
//!
//! The unit fixture is hand-built, and every byte of it is owned by this
//! repository: a minimal SAB body (an ASM-lineage header, one
//! `asmheader`, one `body`/`lump`/`shell` chain over a closed
//! tetrahedron of a few made-up points, the `End-of-ASM-data` marker),
//! written by the crate's own SAB writer and wrapped in a hand-built
//! container frame, so [`ToolsetObject::element_solids`] is exercised on
//! bytes we wrote — no part of it is extracted from any drawing.
//!
//! The full corpus sweep (all six graded tutorial sites, 22 solution
//! streams) and the streams' world-coordinate checks need the real
//! drawings; both run only when `ACADRUST_CIVIL_TUTORIALS_DIR` names the
//! Civil Tutorials Drawings folder (D013). No drawing content is
//! embedded here.
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetObject;
use acadrust::entities::acis::{
    SabReader, SabWriter, SatDocument, SatPointer, SatRecord, SatToken, SatVersion, Sense,
    Sidedness,
};
use acadrust::io::dwg::dwg_stream_writers::DwgMergedWriter;
use acadrust::io::dwg::{DwgReader, DwgReferenceType, DwgVersion};
use acadrust::objects::ObjectType;
use acadrust::types::{DxfVersion, Handle};
use std::collections::VecDeque;
use std::path::Path;

// ===========================================================================
// The hand-built unit fixture
// ===========================================================================

/// The tetrahedron's four corners: invented values, exactly representable
/// in f64 so the round trip through the binary writer is bit-exact.
const CORNERS: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [4.0, 0.0, 0.0],
    [0.0, 4.0, 0.0],
    [0.0, 0.0, 4.0],
];

/// The four faces, each a triangle of corner indices wound so its normal
/// points out of the tetrahedron.
const FACES: [[usize; 3]; 4] = [
    [0, 2, 1], // the z = 0 face
    [0, 1, 3], // the y = 0 face
    [0, 3, 2], // the x = 0 face
    [1, 2, 3], // the slanted face
];

const FIXTURE_DATE: &str = "Thu Jan 01 00:00:00 2026";
const FIXTURE_PRODUCT: &str = "acadrust-unit-fixture";

/// The hand-built SAB body: one `asmheader`, one `body`/`lump`/`shell`
/// chain over the closed tetrahedron (4 points, 4 vertices, 6 edges, 12
/// coedges, 4 loops, 4 planar faces, 4 plane surfaces, 6 straight
/// curves), the `End-of-ASM-data` marker, nothing else. The header is an
/// ASM-lineage version (the ShapeManager shape the streams carry), so
/// the writer closes the body with the ASM marker.
fn hand_built_body() -> SatDocument {
    let mut doc = SatDocument::new();
    doc.header.version = SatVersion::new(229, 0, 0);
    doc.header.num_bodies = 1;
    doc.header.product_id = FIXTURE_PRODUCT.into();
    doc.header.product_version = "hand-built".into();
    doc.header.date = FIXTURE_DATE.into();
    doc.header.spatial_resolution = 1e-6;
    doc.header.normal_tolerance = 1e-6;
    doc.header.resfit_tolerance = Some(1e-10);

    // The asmheader (index 0), invented values in the record's shape.
    let mut asm = SatRecord::new(0, "asmheader");
    asm.attribute = SatPointer::NULL;
    asm.subtype_id = -1;
    asm.tokens = vec![
        SatToken::Integer(700),
        SatToken::Integer(7),
        SatToken::Integer(0),
        SatToken::Integer(0),
        SatToken::String(FIXTURE_PRODUCT.into()),
        SatToken::String("1.0".into()),
        SatToken::String(FIXTURE_DATE.into()),
    ];
    doc.records.push(asm);

    // The body (index 1); its lump pointer is patched once the lump exists.
    let mut body = SatRecord::new(1, "body");
    body.attribute = SatPointer::NULL;
    body.tokens = vec![
        SatToken::Pointer(SatPointer::NULL), // next body
        SatToken::Pointer(SatPointer::NULL), // lump — patched below
        SatToken::Pointer(SatPointer::NULL), // wire
        SatToken::Pointer(SatPointer::NULL), // transform
    ];
    doc.records.push(body);

    // Points and vertices, one per corner.
    let points: Vec<i32> = CORNERS
        .iter()
        .map(|&[x, y, z]| doc.add_point(x, y, z))
        .collect();
    let vertices: Vec<i32> = points
        .iter()
        .map(|&p| doc.add_vertex(SatPointer::NULL, SatPointer::new(p)))
        .collect();

    // The six unique edges, canonical direction the lower corner first;
    // each carries a straight curve through its corners.
    let mut edge_of = std::collections::HashMap::new();
    let mut canon = std::collections::HashMap::new();
    for face in FACES {
        for i in 0..3 {
            let (a, b) = (face[i], face[(i + 1) % 3]);
            let key = [a.min(b), a.max(b)];
            if edge_of.contains_key(&key) {
                continue;
            }
            let (sp, ep) = (CORNERS[a], CORNERS[b]);
            let dir = [ep[0] - sp[0], ep[1] - sp[1], ep[2] - sp[2]];
            let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
            let unit = [dir[0] / len, dir[1] / len, dir[2] / len];
            let curve = doc.add_straight_curve(sp, unit);
            let edge = doc.add_edge(
                SatPointer::new(vertices[a]),
                0.0,
                SatPointer::new(vertices[b]),
                len,
                SatPointer::NULL,
                SatPointer::new(curve),
                Sense::Forward,
            );
            edge_of.insert(key, edge);
            canon.insert(key, a);
        }
    }

    // One plane surface per face: root the first corner, the normal the
    // face's winding cross product, u along its first edge.
    let surfaces: Vec<i32> = FACES
        .iter()
        .map(|face| {
            let (a, b, c) = (CORNERS[face[0]], CORNERS[face[1]], CORNERS[face[2]]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let mut n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let nlen = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            n = [n[0] / nlen, n[1] / nlen, n[2] / nlen];
            let ulen = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
            doc.add_plane_surface(a, n, [u[0] / ulen, u[1] / ulen, u[2] / ulen])
        })
        .collect();

    // Contiguous index layout: coedges, then loops, faces, shell, lump.
    let co_base = doc.records.len() as i32;
    let coedges: usize = FACES.iter().map(|f| f.len()).sum();
    let loop_base = co_base + coedges as i32;
    let face_base = loop_base + FACES.len() as i32;
    let shell_idx = face_base + FACES.len() as i32;
    let lump_idx = shell_idx + 1;

    // The coedges: a closed next/prev ring per face loop; each senses its
    // edge forward when it walks the canonical direction, reversed
    // otherwise. Partners are linked after every coedge exists.
    let mut ring_coedges: Vec<Vec<i32>> = Vec::with_capacity(FACES.len());
    let mut cursor = co_base;
    for (fi, face) in FACES.iter().enumerate() {
        let n = face.len() as i32;
        let start = cursor;
        let mut ring = Vec::with_capacity(face.len());
        for i in 0..face.len() {
            let (a, b) = (face[i], face[(i + 1) % 3]);
            let key = [a.min(b), a.max(b)];
            let edge = edge_of[&key];
            let sense = if canon[&key] == a { Sense::Forward } else { Sense::Reversed };
            let next = start + ((i as i32 + 1) % n);
            let prev = start + ((i as i32 + n - 1) % n);
            let idx = doc.add_coedge(
                SatPointer::new(next),
                SatPointer::new(prev),
                SatPointer::NULL,
                SatPointer::new(edge),
                sense,
                SatPointer::new(loop_base + fi as i32),
            );
            ring.push(idx);
            cursor += 1;
        }
        ring_coedges.push(ring);
    }
    // Partner-link the two coedges of every edge (exactly two: the
    // tetrahedron is closed).
    #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
    for co in edge_of.values() {
        let mine: Vec<i32> = ring_coedges
            .iter()
            .flatten()
            .copied()
            .filter(|idx| {
                doc.records[*idx as usize].token_pointer(4) == Some(SatPointer::new(*co))
            })
            .collect();
        assert_eq!(mine.len(), 2, "every edge of the tetrahedron has two coedges");
        doc.records[mine[0] as usize].tokens[3] = SatToken::Pointer(SatPointer::new(mine[1]));
        doc.records[mine[1] as usize].tokens[3] = SatToken::Pointer(SatPointer::new(mine[0]));
    }

    // One loop per face, then the faces, the shell, the lump.
    for (fi, ring) in ring_coedges.iter().enumerate() {
        doc.add_loop(
            SatPointer::NULL,
            SatPointer::new(ring[0]),
            SatPointer::new(face_base + fi as i32),
        );
    }
    for fi in 0..FACES.len() {
        let next_face = (fi + 1 < FACES.len())
            .then(|| SatPointer::new(face_base + fi as i32 + 1))
            .unwrap_or(SatPointer::NULL);
        doc.add_face(
            next_face,
            SatPointer::new(loop_base + fi as i32),
            SatPointer::new(shell_idx),
            SatPointer::new(surfaces[fi]),
            Sense::Forward,
            Sidedness::Single,
        );
    }
    doc.add_shell(SatPointer::new(face_base), SatPointer::new(lump_idx));
    doc.add_lump(SatPointer::new(shell_idx), SatPointer::new(1));
    doc.records[1].tokens[1] = SatToken::Pointer(SatPointer::new(lump_idx));

    doc.complete_brep_links();
    doc.header.num_records = doc.records.len();
    doc
}

/// The body's bytes, as this crate's own SAB writer emits them: the
/// repository owns every byte of the fixture.
fn fixture_sab() -> Vec<u8> {
    SabWriter::write(&hand_built_body())
}

/// One element of the hand-built container frame: a face carrying `sab`
/// bytes as its modeler stream, or a group (which carries none).
enum Element {
    Face(Vec<u8>),
    Group,
}

/// The hand-built graded-site container record (`AECC_FEATURE_STYLE`),
/// per the frame grammar in `src/classes/civil/topology.rs`: the shared
/// head, an empty elevation-point table, the one element (a face with
/// its stream, or a group), the face's gated sub-graph (empty), and the
/// element's tail. Returns the raw record and its handle bits, ready
/// for an [`ToolsetObject`].
fn container_record(element: &Element) -> (Vec<u8>, i64) {
    let version = DxfVersion::AC1032;
    let mut writer =
        DwgMergedWriter::new(DwgVersion::from_dxf_version(version).unwrap(), version);
    writer.write_object_type(500);
    writer.main_mut().write_handle_undefined(0x1000);
    writer.write_bit_short(0); // EED terminator.
    writer.write_handle(DwgReferenceType::SoftPointer, 0x1F); // owner
    writer.write_bit_long(0); // no reactors.
    writer.write_bit(true); // no extension dictionary.
    writer.write_bit(false); // no DS data.

    let w = writer.main_mut();
    // The elevation-point table head, empty.
    w.write_bit_short(0x04BE);
    w.write_bit_long(0); // BL key: a site container.
    w.write_bit_long(0);
    w.write_bit_long(0);
    w.write_bit_long(32);
    for bit in [false, true, true, true, false, true, false] {
        w.write_bit(bit);
    }
    w.write_bit_long(1); // next free key
    w.write_bit_long(0); // no elevation points

    // The elements: one.
    w.write_bit_long(2); // next free element id
    w.write_bit_long(1); // count
    w.write_bit_long(1); // element id
    match element {
        Element::Face(sab) => {
            w.write_bit_long(1); // kind: a face
            w.write_bit_long(1); // id again
            w.write_bit_long(0); // flags
            w.write_bit_double(0.0);
            for _ in 0..7 {
                w.write_bit_long(0);
            }
            w.write_bit(false);
            w.write_bit(false);
            w.write_bit_short(2);
            // The face's modeler stream: bytes we own.
            w.write_bytes(sab);
            for want in [3, 0, 0, 1, 0] {
                w.write_bit_long(want);
            }
            // The face's own elements: none.
            w.write_bit_long(1);
            w.write_bit_long(0);
            // The gate and the (empty) sub-graph.
            w.write_bit_long(0x8000_0001u32 as i32);
            w.write_bit_long(1); // nodes: next free id, no nodes, first id 0
            w.write_bit_long(0);
            w.write_bit_long(0);
            w.write_bit_long(1); // edges: the standard empty form
            w.write_bit_long(0);
            w.write_bit_long(1); // faces: next free id, no faces
            w.write_bit_long(0);
            // The element's tail.
            w.write_bit_long(0);
            w.write_bit_long(0); // parent group
            w.write_bit_long(0); // previous face
            w.write_bit_long(0); // next face
            w.write_bit_double(0.0);
            w.write_bit_double(0.0);
        }
        Element::Group => {
            w.write_bit_long(2); // kind: a group — no stream, no tail grammar
            w.write_bit_long(1); // id again
            w.write_bit_long(0); // flags
            w.write_bit_double(0.0);
            for _ in 0..7 {
                w.write_bit_long(0);
            }
        }
    }

    let raw = writer.merge();
    let handle_bits = raw.len() as i64 * 8 - writer.handle_start_bits();
    (raw, handle_bits)
}

/// The hand-built container: an `AECC_FEATURE_STYLE` object whose raw
/// record wraps the fixture stream.
fn container(element: &Element) -> ToolsetObject {
    let (raw, handle_bits) = container_record(element);
    let mut object = ToolsetObject::new("AECC_FEATURE_STYLE", Handle::new(0x1000), Handle::new(0x1F));
    object.raw_dwg_data = Some(raw);
    object.raw_dwg_handle_bits = handle_bits;
    object.raw_dwg_version = Some(DxfVersion::AC1032);
    object
}

fn face_container() -> ToolsetObject {
    container(&Element::Face(fixture_sab()))
}

// ===========================================================================
// Shared structural helpers (also used by the env-gated corpus sweep)
// ===========================================================================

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

/// Records unreachable from the body, the asmheader excepted.
fn unreachable_from_body(doc: &SatDocument) -> Vec<&str> {
    let adj = adjacency(doc);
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
    doc.records
        .iter()
        .enumerate()
        .filter(|(i, r)| !seen[*i] && r.entity_type != "asmheader")
        .map(|(_, r)| r.entity_type.as_str())
        .collect()
}

/// Coedge partner references are symmetric: every coedge that references
/// a coedge is referenced back.
fn coedge_partners_pair(doc: &SatDocument) -> bool {
    let pointers = refs(doc);
    let coedge = |i: usize| doc.records[i].entity_type.contains("coedge");
    pointers
        .iter()
        .filter(|(_, target)| *target >= 0)
        .filter(|(i, target)| coedge(*i) && coedge(*target as usize))
        .all(|(i, target)| {
            pointers
                .iter()
                .any(|(j, t)| *j == *target as usize && *t == *i as i32)
        })
}

// ===========================================================================
// The hand-built fixture's structural assertions
// ===========================================================================

#[test]
fn the_hand_built_frame_yields_its_body() {
    let object = face_container();
    let solids = object.element_solids().expect("the frame reads");
    assert_eq!(solids.len(), 1, "one stream in the frame");
    let doc = &solids[0];
    // The header is ours: invented product strings, an ASM-lineage
    // version, the tolerances we set.
    assert_eq!(doc.header.product_id, FIXTURE_PRODUCT);
    assert_eq!(doc.header.product_version, "hand-built");
    assert_eq!(doc.header.version, SatVersion::new(229, 0, 0));
    assert_eq!(
        (doc.header.spatial_resolution, doc.header.normal_tolerance),
        (1e-6, 1e-6)
    );
    assert_eq!(doc.header.resfit_tolerance, Some(1e-10));
    // One asmheader, one body, one closed chain, no other class.
    let census = |doc: &SatDocument, name: &str| {
        doc.records.iter().filter(|r| r.entity_type == name).count()
    };
    assert_eq!(census(doc, "asmheader"), 1);
    assert_eq!(census(doc, "body"), 1);
    for (name, want) in [
        ("lump", 1),
        ("shell", 1),
        ("face", 4),
        ("loop", 4),
        ("plane-surface", 4),
        ("coedge", 12),
        ("edge", 6),
        ("vertex", 4),
        ("point", 4),
        ("straight-curve", 6),
    ] {
        assert_eq!(census(doc, name), want, "{name} count");
    }
    assert_eq!(doc.records.len(), 48);
}

#[test]
fn the_hand_built_chain_closes() {
    let doc = SabReader::read(&fixture_sab()).unwrap();
    // Every reference resolves inside the document.
    let n = doc.records.len() as i32;
    for (_, target) in refs(&doc) {
        assert!(
            target == -1 || (0..n).contains(&target),
            "reference to {target} of {n} records"
        );
    }
    // Coedge partners pair, and the body reaches every record but the
    // asmheader: the chain closes.
    assert!(coedge_partners_pair(&doc), "coedge partners pair");
    assert!(
        unreachable_from_body(&doc).is_empty(),
        "records unreachable from the body"
    );
    // The stream is exactly its records: the writer's payload ends at
    // the End-of-ASM-data marker.
    let (parsed, used) = SabReader::read_with_consumed(&fixture_sab()).unwrap();
    assert_eq!(used, fixture_sab().len(), "the stream is exactly its records");
    assert_eq!(parsed.records.len(), doc.records.len());
}

#[test]
fn the_made_up_points_come_back_verbatim() {
    let doc = SabReader::read(&fixture_sab()).unwrap();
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
    assert_eq!(points.len(), CORNERS.len());
    for corner in &CORNERS {
        assert!(
            points.iter().any(|p| p.0 == corner[0] && p.1 == corner[1] && p.2 == corner[2]),
            "corner {corner:?} among the parsed points"
        );
    }
}

#[test]
fn truncated_corrupted_and_wrong_magic_refuse() {
    let data = fixture_sab();
    // Truncated: the last record's bytes missing.
    SabReader::read(&data[..data.len() - 1]).unwrap_err();
    SabReader::read(&data[..data.len() / 2]).unwrap_err();
    // Corrupted: an undefined tag byte inside the record chain.
    let mut bad = data.clone();
    let at = data.len() - 8;
    bad[at] = 0xFF;
    SabReader::read(&bad).unwrap_err();
    // Wrong magic: a non-SAB payload.
    let mut wrong = data.clone();
    wrong[0] = b'X';
    SabReader::read(&wrong).unwrap_err();
    SabReader::read(&[]).unwrap_err();
}

#[test]
fn a_stream_that_does_not_parse_refuses_the_walk() {
    // The frame reads a stream only where it says one sits; a stream
    // that does not parse refuses the whole walk (None), never a guess.
    let mut bad_magic = fixture_sab();
    bad_magic[0] ^= 0xFF;
    assert_eq!(container(&Element::Face(bad_magic)).element_solids(), None);

    let truncated = fixture_sab()[..fixture_sab().len() / 2].to_vec();
    assert_eq!(container(&Element::Face(truncated)).element_solids(), None);
}

#[test]
fn an_element_without_a_stream_contributes_nothing() {
    // A group element carries no modeler stream: the container reads,
    // and holds no solids — the ungraded-site shape.
    let object = container(&Element::Group);
    let solids = object.element_solids().expect("the frame reads");
    assert!(solids.is_empty(), "a group carries no stream");
}

#[test]
fn the_class_gate_refuses() {
    // The same raw record under another DXF name is not a graded site.
    let (raw, handle_bits) = container_record(&Element::Face(fixture_sab()));
    let mut other = ToolsetObject::new("AECC_SITE", Handle::new(0x1000), Handle::new(0x1F));
    other.raw_dwg_data = Some(raw);
    other.raw_dwg_handle_bits = handle_bits;
    other.raw_dwg_version = Some(DxfVersion::AC1032);
    assert_eq!(other.element_solids(), None);
}

// ===========================================================================
// The env-gated corpus sweep (needs the Civil Tutorials Drawings)
// ===========================================================================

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
            .get(&Handle::new(*handle))
            .map(|o| match o {
                ObjectType::Civil(a) => a.element_solids()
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
        assert!(
            unreachable_from_body(doc).is_empty(),
            "stream {k}: unreachable records"
        );
    }
    assert_eq!(total_refs, 37_892, "references across the 22 streams");
}

/// The world-coordinate proof, which needs the real drawings: the
/// streams' points are the grading solutions' drawing coordinates, not
/// object-space ones — every point of every graded container's streams
/// lies inside its drawing's own extents (kilometre-scale x/y, z in the
/// hundreds of metres).
#[test]
fn the_stream_points_are_the_drawing_s_world_coordinates() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
        println!("ACADRUST_CIVIL_TUTORIALS_DIR not set — nothing to prove");
        return;
    };
    const GRADED: &[(&str, u64)] = &[
        ("Grading-3A.dwg", 0xC69),
        ("Grading-4.dwg", 0xBB4),
        ("Grading-5.dwg", 0xBB4),
        ("Grading-6.dwg", 0x3533),
        ("Grading-7.dwg", 0x3533),
        ("Grading-8.dwg", 0x3533),
    ];
    for (name, handle) in GRADED {
        let doc = DwgReader::from_file(&Path::new(&dir).join(name))
            .unwrap_or_else(|e| panic!("{name}: open: {e}"))
            .read()
            .unwrap_or_else(|e| panic!("{name}: read: {e}"));
        let (min, max) = (
            doc.header.model_space_extents_min,
            doc.header.model_space_extents_max,
        );
        let (min, max) = ((min.x, min.y, min.z), (max.x, max.y, max.z));
        println!("{name}: extents {min:?} .. {max:?}");
        let solids = match doc.objects.get(&Handle::new(*handle)) {
            Some(ObjectType::Civil(a)) => a
                .element_solids()
                .unwrap_or_else(|| panic!("{name} 0x{handle:X}: the elements refuse")),
            _ => panic!("{name}: no arch record at 0x{handle:X}"),
        };
        assert!(!solids.is_empty(), "{name}: solution streams");
        let mut checked = 0usize;
        for solid in &solids {
            for record in &solid.records {
                if record.entity_type != "point" {
                    continue;
                }
                for token in &record.tokens {
                    let Some((x, y, z)) = coordinates(token) else { continue };
                    // All finite, and inside the drawing's own extents
                    // (a drawing-unit margin for the extent box itself).
                    assert!(x.is_finite() && y.is_finite() && z.is_finite());
                    assert!(
                        x >= min.0 - 1.0 && x <= max.0 + 1.0,
                        "{name}: stream x {x} outside extents {min:?}..{max:?}"
                    );
                    assert!(
                        y >= min.1 - 1.0 && y <= max.1 + 1.0,
                        "{name}: stream y {y} outside extents {min:?}..{max:?}"
                    );
                    assert!(
                        z >= min.2 - 1.0 && z <= max.2 + 1.0,
                        "{name}: stream z {z} outside extents {min:?}..{max:?}"
                    );
                    checked += 1;
                }
            }
        }
        println!("{name}: {checked} stream points inside the drawing's extents");
        assert!(checked > 0, "{name}: no stream points to prove");
    }
}
