//! The `ASM BinaryFile4` SAB emitter's validation: the typed model writes
//! bytes that re-decode to the same model, the captured Grading-3A stream 2
//! round-trips **byte-identically**, the minimal planar triangle validates
//! through the crate's regular `SabReader`, and the format constants are
//! verified.
//!
//! Provenance of the fixture: `tests/fixtures/asm_sab/G3A_C69_s2.sab` is the
//! 6,937-byte ShapeManager stream of the Grading-3A tutorial drawing's
//! (`Grading-3A.dwg`, D013 corpus) site container's second element —
//! extracted at the recorded bit span of the container walk (the same
//! extraction the validated python emitter drill proved byte-identical).

use acadrust::entities::acis::{
    AsmClass, AsmEntity, AsmModel, AsmSabErrorKind, AsmSabReader, AsmSabWriter, AsmToken, SabReader,
};

const STREAM_2: &[u8] = include_bytes!("fixtures/asm_sab/G3A_C69_s2.sab");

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

// ---------------------------------------------------------------------------
// The captured-stream round-trip (R1 byte identity + the SabReader gate)
// ---------------------------------------------------------------------------

#[test]
fn captured_grading_stream_round_trips_byte_identically() {
    // Decode → emit is byte-identical to the capture.
    let model = AsmSabReader::read(STREAM_2).expect("the captured stream decodes");
    let emitted = AsmSabWriter::write(&model);
    assert_eq!(
        emitted.len(),
        STREAM_2.len(),
        "emitted size {} vs captured {}",
        emitted.len(),
        STREAM_2.len()
    );
    assert_eq!(
        emitted, STREAM_2,
        "the emitted stream must be byte-identical to the capture"
    );

    // And decoding its own output is the identity on the model.
    let redecoded = AsmSabReader::read(&emitted).expect("the emitted stream decodes");
    assert_eq!(model, redecoded);
}

#[test]
fn captured_stream_parses_with_the_crate_reader_before_and_after() {
    let model = AsmSabReader::read(STREAM_2).expect("decodes");
    let emitted = AsmSabWriter::write(&model);

    // The crate's regular SabReader parses the capture ...
    let doc = SabReader::read(STREAM_2).expect("the capture parses as SAB");
    let of_emitted = SabReader::read(&emitted).expect("the emitted bytes parse as SAB");

    assert_eq!(
        doc.records.len(),
        of_emitted.records.len(),
        "the same record count before and after the typed round-trip"
    );
    assert_eq!(doc.records.len(), model.entities.len());
    for (a, b) in doc.records.iter().zip(&of_emitted.records) {
        assert_eq!(a.entity_type, b.entity_type, "same class order");
    }
}

#[test]
fn captured_stream_census_and_reference_graph() {
    let model = AsmSabReader::read(STREAM_2).expect("decodes");

    // The recorded census of the capture (112 records + the end marker).
    assert_eq!(model.entities.len(), 112);
    assert_eq!(
        census(&model),
        vec![
            ("asmheader".into(), 1),
            ("body".into(), 1),
            ("coedge".into(), 20),
            ("edge".into(), 20),
            ("face".into(), 2),
            ("loop".into(), 2),
            ("lump".into(), 2),
            ("plane-surface".into(), 2),
            ("point".into(), 20),
            ("shell".into(), 2),
            ("straight-curve".into(), 20),
            ("vertex".into(), 20),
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

    // The world-space points: 20 of them, matching the capture's.
    let points = model
        .entities
        .iter()
        .filter_map(|e| match &e.class {
            AsmClass::Point { position, .. } => Some(*position),
            _ => None,
        })
        .count();
    assert_eq!(points, 20);
}

// ---------------------------------------------------------------------------
// The minimal SAB: one planar-face body (a triangle)
// ---------------------------------------------------------------------------

/// The typed triangle: body → lump → shell → face → loop → 3 coedges →
/// 3 edges → 3 vertices → 3 points, one plane-surface, three
/// straight-curves, the asmheader. Field roles follow the validated
/// grammar; the layout mirrors the captured single-face bodies.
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
    for (origin, direction) in [(a, d_ab), (b, d_bc), (c, d_ca)] {
        model.push(AsmClass::StraightCurve {
            head: -1,
            origin,
            direction,
            parameter_range: None,
        });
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
fn minimal_planar_triangle_emits_and_validates() {
    let model = triangle_model();
    assert_eq!(model.entities.len(), 22, "asmheader + 21 records");

    let emitted = AsmSabWriter::write(&model);
    assert_eq!(
        AsmSabReader::read(&emitted).expect("re-decodes"),
        model,
        "decode ∘ emit is the identity on the typed model"
    );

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
    // Damaging the end word (the last 4 bytes) is detected.
    let mut damaged = STREAM_2.to_vec();
    damaged[STREAM_2.len() - 1] ^= 0xff;
    let err = AsmSabReader::read(&damaged).unwrap_err();
    assert!(
        matches!(err.kind, AsmSabErrorKind::EndWordMismatch(_)),
        "{err:?}"
    );

    // A truncated stream refuses.
    assert_eq!(
        AsmSabReader::read(&STREAM_2[..STREAM_2.len() - 1])
            .unwrap_err()
            .kind,
        AsmSabErrorKind::UnexpectedEof
    );

    // A foreign magic refuses.
    let mut wrong_magic = STREAM_2.to_vec();
    wrong_magic[0] = b'X';
    assert_eq!(
        AsmSabReader::read(&wrong_magic).unwrap_err().kind,
        AsmSabErrorKind::InvalidMagic
    );
}
