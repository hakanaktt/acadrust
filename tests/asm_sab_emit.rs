//! The `ASM BinaryFile4` SAB emitter's validation: the typed model writes
//! bytes that re-decode to the same model **byte-identically**, on bodies
//! hand-built from made-up values — nothing extracted from a drawing ships
//! in the repository (the vendor-content ruling of PRs #852/#856).
//!
//! The 22-stream corpus comparison (decode → emit → byte-compare over the
//! solution streams the six graded tutorial containers carry) needs the
//! real drawings; it runs only when `ACADRUST_CIVIL_TUTORIALS_DIR` names
//! the local Civil Tutorials Drawings folder (D013). No drawing content is
//! embedded here.

use acadrust::entities::acis::{
    AsmClass, AsmEntity, AsmModel, AsmSabErrorKind, AsmSabReader, AsmSubtype, AsmSabWriter,
    AsmToken, SabReader,
};

fn census(model: &AsmModel) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for entity in &model.entities {
        let name = entity.class.lineage().join("-");
        match counts.iter_mut().find(|(n, _)| *n == name) {
            Some((_, c)) => *c += 1,
            None => counts.push((name, 1)),
        }
    }
    counts.sort();
    counts
}

/// The adjacency of the reference graph (absolute record indexes).
fn graph(model: &AsmModel) -> Vec<Vec<usize>> {
    let refs_of = |class: &AsmClass| -> Vec<i32> {
        match class {
            AsmClass::Body {
                head,
                first_lump,
                tail,
            } => {
                vec![*head, *first_lump, tail[0], tail[1]]
            }
            AsmClass::Lump {
                head,
                next_lump,
                shell,
                body,
            } => {
                vec![*head, *next_lump, *shell, *body]
            }
            AsmClass::Shell {
                head,
                first_face,
                mid,
                lump,
            } => {
                let mut v = head.to_vec();
                v.extend([*first_face, *mid, *lump]);
                v
            }
            AsmClass::Face {
                prev,
                next,
                first_loop,
                shell,
                mid,
                surface,
                ..
            } => {
                vec![*prev, *next, *first_loop, *shell, *mid, *surface]
            }
            AsmClass::Loop {
                head,
                first_coedge,
                face,
            } => {
                vec![head[0], head[1], *first_coedge, *face]
            }
            AsmClass::Coedge {
                head,
                next,
                prev,
                partner,
                edge,
                loop_,
                pcurve,
                extension,
                ..
            } => {
                let mut v = vec![*head, *next, *prev, *partner, *edge, *loop_, *pcurve];
                v.extend(extension.iter().filter_map(|t| match t {
                    AsmToken::Ref(r) => Some(*r),
                    _ => None,
                }));
                v
            }
            AsmClass::Edge {
                head,
                start_vertex,
                end_vertex,
                coedge,
                curve,
                extension,
                ..
            } => {
                let mut v = vec![*head, *start_vertex, *end_vertex, *coedge, *curve];
                v.extend(extension.iter().filter_map(|t| match t {
                    AsmToken::Ref(r) => Some(*r),
                    _ => None,
                }));
                v
            }
            AsmClass::Vertex {
                head,
                edge,
                point,
                extension,
                ..
            } => {
                let mut v = vec![*head, *edge, *point];
                v.extend(extension.iter().filter_map(|t| match t {
                    AsmToken::Ref(r) => Some(*r),
                    _ => None,
                }));
                v
            }
            AsmClass::Pcurve {
                head,
                surface,
                inline,
                ..
            } => {
                let mut v = surface.map(|s| vec![s]).unwrap_or_default();
                v.push(*head);
                v.extend(inline.iter().filter_map(|t| match t {
                    AsmToken::Ref(r) => Some(*r),
                    _ => None,
                }));
                v
            }
            AsmClass::NameAttrib { head, owner, .. } => vec![head[0], head[1], *owner],
            _ => Vec::new(),
        }
    };
    model
        .entities
        .iter()
        .map(|entity| {
            let mut out = refs_of(&entity.class);
            if entity.attribute != -1 {
                out.push(entity.attribute);
            }
            out.into_iter()
                .filter(|r| *r != -1)
                .map(|r| r as usize)
                .collect()
        })
        .collect()
}

/// Decode → emit is the identity on the model's own bytes.
fn assert_byte_stable(model: &AsmModel) {
    let emitted = AsmSabWriter::write(model);
    let redecoded = AsmSabReader::read(&emitted).expect("the emitted stream decodes");
    assert_eq!(&redecoded, model, "decode ∘ emit is the identity on the typed model");
    let reemitted = AsmSabWriter::write(&redecoded);
    assert_eq!(reemitted, emitted, "the emitted bytes must be byte-stable");
}

// ---------------------------------------------------------------------------
// The hand-built planar body (a triangle of made-up values)
// ---------------------------------------------------------------------------

/// The typed triangle: body → lump → shell → face → loop → 3 coedges →
/// 3 edges → 3 vertices → 3 points, one plane-surface, three
/// straight-curves, the asmheader. Field roles follow the validated
/// grammar; the layout mirrors the corpus's single-face bodies.
fn triangle_model() -> AsmModel {
    let a = [0.0, 0.0, 0.0];
    let b = [10.0, 0.0, 0.0];
    let c = [0.0, 8.0, 0.0];
    let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let unit = |v: [f64; 3]| {
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / n, v[1] / n, v[2] / n]
    };
    let d_ab = unit(sub(b, a));
    let d_bc = unit(sub(c, b));
    let d_ca = unit(sub(a, c));

    let mut model = AsmModel::default();
    model.push(AsmClass::AsmHeader {
        version: "229.2.0.65535".into(),
    }); // 0
    let body = model.push(AsmClass::Body {
        head: -1,
        first_lump: 2,
        tail: [-1, -1],
    }); // 1
    let lump = model.push(AsmClass::Lump {
        head: -1,
        next_lump: -1,
        shell: 3,
        body,
    }); // 2
    let shell = model.push(AsmClass::Shell {
        head: [-1; 3],
        first_face: 4,
        mid: -1,
        lump,
    }); // 3
        // Face 4 and loop 5 reference each other; the indexes are fixed.
    let face = model.push(AsmClass::Face {
        prev: -1,
        next: -1,
        first_loop: 5,
        shell,
        mid: -1,
        surface: 9,
        sense: false,
        side: false,
        third_sense: None,
    }); // 4
    let _ = face;
    let _ = model.push(AsmClass::Loop {
        head: [-1; 2],
        first_coedge: 6,
        face: 4,
    }); // 5
        // Coedges 6, 7, 8: the loop's cycle.
    for (i, edge) in [10i32, 11, 12].into_iter().enumerate() {
        let next = 6 + (i as i32 + 1) % 3;
        let prev = 6 + (i as i32 + 2) % 3;
        model.push(AsmClass::Coedge {
            tolerant: false,
            head: -1,
            next,
            prev,
            partner: -1,
            edge,
            sense: true,
            loop_: 5,
            subtype_id: 0,
            pcurve: -1,
            extension: Vec::new(),
        });
    }
    model.push(AsmClass::PlaneSurface {
        head: -1,
        origin: a,
        normal: [0.0, 0.0, 1.0],
        u_direction: [1.0, 0.0, 0.0],
        unknown: [false; 5],
    }); // 9
    let len = |u: [f64; 3], v: [f64; 3]| (u[0] * v[0] + u[1] * v[1] + u[2] * v[2]).sqrt();
    let lens = [
        len(sub(b, a), sub(b, a)),
        len(sub(c, b), sub(c, b)),
        len(sub(a, c), sub(a, c)),
    ];
    // Edges 10..12 with vertices 13..15 and curves 16..18.
    let verts = [13i32, 14, 15];
    for i in 0..3 {
        let (v_start, v_end) = (verts[i], verts[(i + 1) % 3]);
        model.push(AsmClass::Edge {
            tolerant: false,
            head: -1,
            start_vertex: v_start,
            start_param: 0.0,
            end_vertex: v_end,
            end_param: lens[i],
            coedge: 6 + i as i32,
            curve: 16 + i as i32,
            sense: false,
            marker: "unknown".into(),
            extension: Vec::new(),
        });
    }
    for (i, edge) in [10i32, 11, 12].into_iter().enumerate() {
        model.push(AsmClass::Vertex {
            tolerant: false,
            head: -1,
            edge,
            subtype_id: 0,
            point: 19 + i as i32,
            extension: Vec::new(),
        });
    }
    for (i, (origin, direction)) in [(a, d_ab), (b, d_bc), (c, d_ca)].into_iter().enumerate() {
        // The first two edges bounded (a populated range: `true f64
        // true f64` on the wire), the last unbounded (`false false`) —
        // both polarity forms, on made-up values.
        let parameter_range = if i < 2 {
            Some((-2.5 + i as f64, lens[i]))
        } else {
            None
        };
        model.push(AsmClass::StraightCurve { head: -1, origin, direction, parameter_range });
    }
    for p in [a, b, c] {
        model.push(AsmClass::Point {
            head: -1,
            position: p,
        });
    }
    model
}

#[test]
fn hand_built_body_round_trips_byte_identically() {
    let model = triangle_model();
    assert_eq!(model.entities.len(), 22, "asmheader + 21 records");
    assert_byte_stable(&model);
}

#[test]
fn hand_built_body_census_and_reference_graph() {
    let model = triangle_model();

    assert_eq!(
        census(&model),
        vec![
            ("asmheader".into(), 1),
            ("body".into(), 1),
            ("coedge".into(), 3),
            ("edge".into(), 3),
            ("face".into(), 1),
            ("loop".into(), 1),
            ("lump".into(), 1),
            ("plane-surface".into(), 1),
            ("point".into(), 3),
            ("shell".into(), 1),
            ("straight-curve".into(), 3),
            ("vertex".into(), 3),
        ]
    );

    // Every reference resolves inside the record stream.
    let adj = graph(&model);
    for (i, edges) in adj.iter().enumerate() {
        for &r in edges {
            assert!(r < model.entities.len(), "record {i} refs {r} out of range");
        }
    }

    // BFS from the body reaches every entity (the chain is closed).
    let body = model
        .entities
        .iter()
        .position(|e| matches!(e.class, AsmClass::Body { .. }))
        .expect("a body");
    let mut seen = vec![false; model.entities.len()];
    let mut stack = vec![body];
    while let Some(x) = stack.pop() {
        if seen[x] {
            continue;
        }
        seen[x] = true;
        stack.extend(adj[x].iter().copied());
    }
    let unreached: Vec<usize> = (1..seen.len()).filter(|&i| !seen[i]).collect();
    assert!(
        unreached.is_empty(),
        "unreached from body (the asmheader at 0 is outside the chain): {:?}",
        unreached
            .iter()
            .map(|&i| model.entities[i].class.lineage().join("-"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn minimal_planar_triangle_validates_through_the_crate_reader() {
    let model = triangle_model();
    let emitted = AsmSabWriter::write(&model);

    // The crate's regular SabReader parses the minimal stream cleanly.
    let doc = SabReader::read(&emitted).expect("the minimal SAB parses as SAB");
    let names: Vec<&str> = doc.records.iter().map(|r| r.entity_type.as_str()).collect();
    let count = |n: &str| names.iter().filter(|x| **x == n).count();
    assert_eq!(
        (count("body"), count("lump"), count("shell"), count("face")),
        (1, 1, 1, 1)
    );
    assert_eq!(
        (
            count("loop"),
            count("coedge"),
            count("edge"),
            count("vertex")
        ),
        (1, 3, 3, 3)
    );
    assert_eq!(
        (
            count("point"),
            count("plane-surface"),
            count("straight-curve")
        ),
        (3, 1, 3)
    );
    assert_eq!(
        count("End-of-ASM-data"),
        0,
        "the reader consumes the end marker"
    );

    // The reference graph closes: BFS from the body reaches all 21 entities
    // (index 0 is the asmheader, which nothing references).
    let model2 = AsmSabReader::read(&emitted).unwrap();
    let adj = graph(&model2);
    let body = model2
        .entities
        .iter()
        .position(|e| matches!(e.class, AsmClass::Body { .. }))
        .unwrap();
    let mut seen = vec![false; model2.entities.len()];
    let mut stack = vec![body];
    while let Some(x) = stack.pop() {
        if seen[x] {
            continue;
        }
        seen[x] = true;
        stack.extend(adj[x].iter().copied());
    }
    assert!(!seen[0], "the asmheader is not part of the body chain");
    assert!(
        seen[1..].iter().all(|&s| s),
        "every topology entity is reachable"
    );

    // The coordinates come back bit-exact.
    let bit_eq = |a: f64, b: f64| a.to_bits() == b.to_bits();
    for (i, want) in [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 8.0, 0.0]]
        .into_iter()
        .enumerate()
    {
        match &model2.entities[19 + i].class {
            AsmClass::Point { position, .. } => {
                assert!(position.iter().zip(want).all(|(&x, w)| bit_eq(x, w)))
            }
            other => panic!("expected a point at 19+{i}, got {other:?}"),
        }
    }
}

// ---------------------------------------------------------------------------
// The corpus grammar's other classes, hand-built from made-up values
// ---------------------------------------------------------------------------

/// The grammar's tolerant and analytic classes — a `tcoedge`/`tedge`/
/// `tvertex` chain with extension tails, a cone-surface with its v-range
/// pairs, a bounded ellipse-curve, a pcurve in reference form, a
/// spline-surface with its `net_spl_sur` block, and an intcurve-curve —
/// one record each, made-up values, emitted and read back byte-exactly.
#[test]
fn the_other_corpus_classes_round_trip() {
    let mut model = AsmModel::default();
    model.push(AsmClass::AsmHeader { version: "229.2.0.65535".into() }); // 0
    model.push(AsmClass::Body { head: -1, first_lump: -1, tail: [-1, -1] }); // 1
    model.push(AsmClass::ConeSurface {
        head: -1,
        apex: [1.0, 2.0, 3.0],
        axis: [0.0, 0.0, 1.0],
        major_axis: [4.0, 0.0, 0.0],
        ratio: 0.75,
        unknown: [false, false],
        cos_angle: 0.9487,
        sin_angle: 0.3162,
        major_radius: 4.0,
        unknown_sense: false,
        v_ranges: [
            (true, -3.0),
            (true, 2.5),
            (false, 0.0),
            (false, 0.0),
        ],
    }); // 2
    model.push(AsmClass::EllipseCurve {
        head: -1,
        origin: [0.0, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        major_axis: [4.0, 0.0, 0.0],
        ratio: 0.75,
        unknown: [false, false],
    }); // 3
    model.push(AsmClass::Pcurve {
        head: -1,
        kind: 1,
        surface: Some(2),
        inline: Vec::new(),
        tolerances: [1e-06, 1e-06],
    }); // 4
    model.push(AsmClass::SplineSurface {
        head: -1,
        sense: true,
        net: AsmSubtype {
            name: "net_spl_sur".into(),
            tokens: vec![
                AsmToken::Short(3),
                AsmToken::Short(3),
                AsmToken::Int(4),
                AsmToken::Double(0.0),
                AsmToken::Double(1.0),
                AsmToken::Double(2.0),
                AsmToken::Ident("nullbs".into()),
            ],
        },
        tail: vec![AsmToken::False, AsmToken::False, AsmToken::False, AsmToken::False],
    }); // 5
    model.push(AsmClass::IntcurveCurve {
        head: -1,
        sense: true,
        body: vec![
            AsmToken::True,
            AsmToken::Subtype(AsmSubtype {
                name: "par_int_cur".into(),
                tokens: vec![
                    AsmToken::Int(3),
                    AsmToken::Double(0.5),
                    AsmToken::Subtype(AsmSubtype {
                        name: "nubs".into(),
                        tokens: vec![AsmToken::Short(2), AsmToken::Int(0)],
                    }),
                ],
            }),
        ],
    }); // 6
    // The tolerant chain: coedge 7, edge 8, vertex 9, point 10.
    model.push(AsmClass::Coedge {
        tolerant: true,
        head: -1,
        next: -1,
        prev: -1,
        partner: -1,
        edge: 8,
        sense: true,
        loop_: -1,
        subtype_id: 0,
        pcurve: 4,
        extension: vec![
            AsmToken::Double(0.25),
            AsmToken::Double(0.5),
            AsmToken::Subtype(AsmSubtype {
                name: "exp_par_cur".into(),
                tokens: vec![AsmToken::False, AsmToken::Int(2)],
            }),
        ],
    }); // 7
    model.push(AsmClass::Edge {
        tolerant: true,
        head: -1,
        start_vertex: 9,
        start_param: -1.5,
        end_vertex: -1,
        end_param: 6.25,
        coedge: 7,
        curve: 6,
        sense: false,
        marker: "tangent".into(),
        extension: vec![AsmToken::Double(1e-05), AsmToken::Int(2)],
    }); // 8
    model.push(AsmClass::Vertex {
        tolerant: true,
        head: -1,
        edge: 8,
        subtype_id: 1,
        point: 10,
        extension: vec![AsmToken::Double(1e-06), AsmToken::Double(1e-06), AsmToken::Double(1e-06)],
    }); // 9
    model.push(AsmClass::Point { head: -1, position: [3.5, -2.0, 7.125] }); // 10

    assert_byte_stable(&model);

    // The crate's regular SabReader sees the same record chain.
    let emitted = AsmSabWriter::write(&model);
    let doc = SabReader::read(&emitted).expect("parses as SAB");
    assert_eq!(doc.records.len(), model.entities.len());
    for (record, entity) in doc.records.iter().zip(&model.entities) {
        assert_eq!(record.entity_type, entity.class.lineage().join("-"));
    }
}

// ---------------------------------------------------------------------------
// The attribute chain and the format constants
// ---------------------------------------------------------------------------

#[test]
fn attribute_chain_round_trips() {
    let mut model = AsmModel::default();
    model.push(AsmClass::AsmHeader {
        version: "229.2.0.65535".into(),
    }); // 0
    let attrib = model.push(AsmClass::NameAttrib {
        head: [-1, -1],
        owner: 2,
        flags: [1, 1, 1, 2],
        text: "Footprint Attribute".into(),
    }); // 1
    model.entities.push(AsmEntity {
        attribute: attrib,
        class: AsmClass::Body {
            head: -1,
            first_lump: -1,
            tail: [-1, -1],
        },
    });

    let emitted = AsmSabWriter::write(&model);
    let back = AsmSabReader::read(&emitted).expect("re-decodes");
    assert_eq!(back, model);
    assert_eq!(emitted, AsmSabWriter::write(&back), "byte-stable");

    // The owning body's prefix points at the attribute record, whose owner
    // points back.
    assert_eq!(back.entities[2].attribute, attrib);
    match &back.entities[attrib as usize].class {
        AsmClass::NameAttrib { owner, text, .. } => {
            assert_eq!(*owner, 2);
            assert_eq!(text, "Footprint Attribute");
        }
        other => panic!("expected the attribute record, got {other:?}"),
    }
}

#[test]
fn format_constants_are_verified() {
    let emitted = AsmSabWriter::write(&triangle_model());

    // Damaging the end word (the last 4 bytes) is detected.
    let mut damaged = emitted.clone();
    let last = damaged.len() - 1;
    damaged[last] ^= 0xff;
    let err = AsmSabReader::read(&damaged).unwrap_err();
    assert!(
        matches!(err.kind, AsmSabErrorKind::EndWordMismatch(_)),
        "{err:?}"
    );

    // A truncated stream refuses (mid-word and mid-record).
    assert_eq!(
        AsmSabReader::read(&emitted[..emitted.len() - 1]).unwrap_err().kind,
        AsmSabErrorKind::UnexpectedEof
    );
    assert_eq!(
        AsmSabReader::read(&emitted[..emitted.len() / 2]).unwrap_err().kind,
        AsmSabErrorKind::UnexpectedEof
    );

    // A foreign magic refuses.
    let mut wrong_magic = emitted.clone();
    wrong_magic[0] = b'X';
    assert_eq!(
        AsmSabReader::read(&wrong_magic).unwrap_err().kind,
        AsmSabErrorKind::InvalidMagic
    );

    // The reference-width variant: the magic's trailing byte names the
    // header word; another variant refuses.
    let mut other_width = emitted.clone();
    other_width[14] = b'3';
    assert_eq!(
        AsmSabReader::read(&other_width).unwrap_err().kind,
        AsmSabErrorKind::UnsupportedRefWidth(b'3' as u32)
    );
}

// ---------------------------------------------------------------------------
// The env-gated corpus sweep (needs the Civil Tutorials Drawings)
// ---------------------------------------------------------------------------

/// The corpus proof, which needs the real drawings: the six graded
/// tutorial sites' containers carry 4/2/2/2/6/6 solution streams — 22 in
/// all — and the typed codec reproduces every one of them byte-for-byte:
/// decode → emit is byte-identical to the stream the drawing carries.
#[test]
fn the_corpus_round_trips_byte_identically() {
    use acadrust::io::dwg::DwgReader;
    use acadrust::objects::ObjectType;
    use acadrust::types::Handle;
    use std::path::Path;

    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
        println!("ACADRUST_CIVIL_TUTORIALS_DIR not set — nothing to sweep");
        return;
    };
    const GRADED: &[(&str, u64, usize)] = &[
        ("Grading-3A.dwg", 0xC69, 4),
        ("Grading-4.dwg", 0xBB4, 2),
        ("Grading-5.dwg", 0xBB4, 2),
        ("Grading-6.dwg", 0x3533, 2),
        ("Grading-7.dwg", 0x3533, 6),
        ("Grading-8.dwg", 0x3533, 6),
    ];
    let mut total = 0usize;
    let mut byte_identical = 0usize;
    for (name, handle, want) in GRADED {
        let doc = DwgReader::from_file(&Path::new(&dir).join(name))
            .unwrap_or_else(|e| panic!("{name}: open: {e}"))
            .read()
            .unwrap_or_else(|e| panic!("{name}: read: {e}"));
        let streams = doc
            .objects
            .get(&Handle::new(*handle))
            .map(|o| match o {
                ObjectType::Arch(a) => a.element_solid_streams()
                    .unwrap_or_else(|| panic!("{name} 0x{handle:X}: the elements refuse")),
                _ => panic!("{name} 0x{handle:X}: not an arch record"),
            })
            .unwrap_or_else(|| panic!("{name}: no record at 0x{handle:X}"));
        assert_eq!(streams.len(), *want, "{name} solution streams");
        for (k, bytes) in streams.iter().enumerate() {
            let model = AsmSabReader::read(bytes)
                .unwrap_or_else(|e| panic!("{name} stream {k}: decode: {e}"));
            let emitted = AsmSabWriter::write(&model);
            assert_eq!(
                emitted.len(),
                bytes.len(),
                "{name} stream {k}: emitted size {} vs captured {}",
                emitted.len(),
                bytes.len()
            );
            assert_eq!(&emitted, bytes, "{name} stream {k}: byte-identical");
            byte_identical += 1;
            total += bytes.len();
        }
    }
    assert_eq!(byte_identical, 22, "the corpus' byte-identical streams");
    println!("22/22 streams byte-identical, {total} B of stream content");
}
