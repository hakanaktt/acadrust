//! Proxy graphics: the records acadrust did not type before, the caps, and one accessor for every
//! entity class (#983). All metafile bytes are built in the test.
use acadrust::{
    CheckedProxyGraphicRecord as Rec, CheckedProxyGraphics, EntityType, ProxyGraphicCommand as Cmd,
    ProxyGraphicErrorReason as Why, ProxyLwPolyline, Vector3,
};

fn v(x: f64, y: f64, z: f64) -> Vector3 {
    Vector3::new(x, y, z)
}

fn stream(records: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (kind, payload) in records {
        body.extend_from_slice(&((payload.len() + 8) as u32).to_le_bytes());
        body.extend_from_slice(&kind.to_le_bytes());
        body.extend_from_slice(payload);
    }
    let mut out = ((body.len() + 8) as u32).to_le_bytes().to_vec();
    out.extend_from_slice(&(records.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

fn f64s(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn u32s(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn one(kind: u32, payload: Vec<u8>) -> Rec {
    let mut decoded = CheckedProxyGraphics::decode_checked(&stream(&[(kind, payload)])).unwrap();
    assert_eq!(decoded.records.len(), 1);
    decoded.records.remove(0)
}

/// Decode, check the typed command, encode again and decode again: the same command.
fn round_trip(kind: u32, payload: Vec<u8>, expected: Cmd) {
    let rec = one(kind, payload);
    assert_eq!(rec, Rec::Command(expected.clone()));
    let Rec::Command(cmd) = &rec else {
        panic!("expected Rec::Command")
    };
    assert_eq!(cmd.record_type(), kind);
    let bytes = CheckedProxyGraphics {
        records: vec![rec.clone()],
    }
    .encode_checked()
    .unwrap();
    assert_eq!(
        CheckedProxyGraphics::decode_checked(&bytes)
            .unwrap()
            .records,
        vec![rec]
    );
}

#[test]
fn mesh_8() {
    let mut payload = u32s(&[2, 3]);
    payload.extend(f64s(&(0..18).map(|i| i as f64).collect::<Vec<_>>()));
    payload.extend([9, 9, 9, 9]);
    let vertices = (0..6)
        .map(|i| v(3.0 * i as f64, 3.0 * i as f64 + 1.0, 3.0 * i as f64 + 2.0))
        .collect();
    round_trip(
        8,
        payload,
        Cmd::Mesh {
            rows: 2,
            columns: 3,
            vertices,
            traits: vec![9, 9, 9, 9],
        },
    );
}

#[test]
fn mesh_8_with_impossible_size_is_typed_error() {
    let payload = u32s(&[100_000, 100_000]);
    let err = CheckedProxyGraphics::decode_checked(&stream(&[(8, payload)])).unwrap_err();
    assert_eq!(err.reason, Why::PayloadLength);
    assert_eq!(err.record_type, Some(8));
}

#[test]
fn shell_9() {
    // a quad then a triangle: face list entries 4, 0, 1, 2, 3, 3, 0, 2, 3
    let mut payload = u32s(&[4]);
    payload.extend(f64s(&[0., 0., 0., 1., 0., 0., 1., 1., 0., 0., 1., 0.]));
    payload.extend(u32s(&[9, 4, 0, 1, 2, 3, 3, 0, 2, 3]));
    payload.extend([1, 2, 3, 4]);
    round_trip(
        9,
        payload,
        Cmd::Shell {
            vertices: vec![v(0., 0., 0.), v(1., 0., 0.), v(1., 1., 0.), v(0., 1., 0.)],
            face_list: vec![4, 0, 1, 2, 3, 3, 0, 2, 3],
            traits: vec![1, 2, 3, 4],
        },
    );
}

#[test]
fn shell_9_face_running_past_the_list_is_typed_error() {
    let mut payload = u32s(&[1]);
    payload.extend(f64s(&[0., 0., 0.]));
    payload.extend(u32s(&[3, 5, 0, 0]));
    let err = CheckedProxyGraphics::decode_checked(&stream(&[(9, payload)])).unwrap_err();
    assert_eq!(err.reason, Why::InvalidValue);
}

#[test]
fn xline_12() {
    round_trip(
        12,
        f64s(&[1., 2., 3., 4., 5., 6.]),
        Cmd::XLine([v(1., 2., 3.), v(4., 5., 6.)]),
    );
}

#[test]
fn ray_13() {
    round_trip(
        13,
        f64s(&[0., 0., 0., 0., 1., 0.]),
        Cmd::Ray([v(0., 0., 0.), v(0., 1., 0.)]),
    );
}

#[test]
fn plot_style_name_26() {
    let payload = vec![3, 0, 0, 0, b'a', b'b', 0, 0];
    round_trip(26, payload.clone(), Cmd::PlotStyleName(payload));
}

#[test]
fn push_pop_clip_27_28() {
    let payload = u32s(&[2])
        .into_iter()
        .chain(f64s(&[0., 0., 5., 5.]))
        .collect::<Vec<u8>>();
    round_trip(27, payload.clone(), Cmd::PushClip(payload));
    round_trip(28, vec![], Cmd::PopClip);
    let err = CheckedProxyGraphics::decode_checked(&stream(&[(28, vec![0; 4])])).unwrap_err();
    assert_eq!(err.reason, Why::PayloadLength);
}

#[test]
fn push_transform_30() {
    let payload = f64s(&[
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 5., 6., 7., 1.,
    ]);
    round_trip(30, payload.clone(), Cmd::PushTransform2(payload));
}

#[test]
fn lwpolyline_33() {
    let poly = ProxyLwPolyline {
        flags: 512,
        const_width: None,
        elevation: Some(2.5),
        thickness: None,
        extrusion: Some(v(0., 0., -1.)),
        points: vec![[0., 0.], [10., 0.], [10., 5.5], [0.25, 5.5]],
        bulges: vec![0., 1., 0., -0.5],
        vertex_ids: vec![],
        widths: vec![[0.1, 0.1]; 4],
    };
    assert!(poly.is_closed());
    let bytes = CheckedProxyGraphics {
        records: vec![Rec::Command(Cmd::LwPolyline(Box::new(poly.clone())))],
    }
    .encode_checked()
    .unwrap();
    let back = CheckedProxyGraphics::decode_checked(&bytes).unwrap();
    assert_eq!(
        back.records,
        vec![Rec::Command(Cmd::LwPolyline(Box::new(poly)))]
    );
    // the record type and a length that fits in the stream
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 33);
}

#[test]
fn lwpolyline_33_decodes_default_double_forms() {
    // hand-made bit stream: flags = 0 (bit short "10"), count = 2 (bit long "01" + 0x02),
    // point 0 = (1.0, 2.0) as two raw doubles, point 1: x "01" patch of bytes 0..4 of 1.0 (all zero),
    // y "00" = same as 2.0
    let mut bits: Vec<u8> = Vec::new();
    let mut push = |value: u64, n: usize| {
        for i in (0..n).rev() {
            bits.push((value >> i & 1) as u8);
        }
    };
    push(0b10, 2);
    push(0b01, 2);
    push(2, 8);
    for b in 1.0f64.to_le_bytes().into_iter().chain(2.0f64.to_le_bytes()) {
        push(b as u64, 8);
    }
    push(0b01, 2);
    for _ in 0..4 {
        push(0, 8);
    }
    push(0b00, 2);
    let mut data = vec![0u8; bits.len().div_ceil(8)];
    for (i, b) in bits.iter().enumerate() {
        data[i / 8] |= b << (7 - i % 8);
    }
    let mut payload = (data.len() as u32).to_le_bytes().to_vec();
    payload.extend(&data);
    while !payload.len().is_multiple_of(4) {
        payload.push(0);
    }
    let Rec::Command(Cmd::LwPolyline(poly)) = one(33, payload) else {
        panic!("not typed")
    };
    assert_eq!(poly.points, vec![[1.0, 2.0], [1.0, 2.0]]);
}

#[test]
fn lwpolyline_33_malformed_stays_unknown() {
    let payload = vec![200, 0, 0, 0, 1, 2, 3, 4];
    assert_eq!(
        one(33, payload.clone()),
        Rec::Unknown {
            record_type: 33,
            data: payload
        }
    );
}

#[test]
fn unknown_record_round_trips() {
    let data = vec![1, 2, 3, 4, 5, 6, 7, 8];
    let bytes = stream(&[(99, data.clone()), (21, vec![])]);
    let decoded = CheckedProxyGraphics::decode_checked(&bytes).unwrap();
    assert_eq!(
        decoded.records[0],
        Rec::Unknown {
            record_type: 99,
            data
        }
    );
    assert_eq!(decoded.encode_checked().unwrap(), bytes);
}

#[test]
fn record_count_over_cap_is_typed_error() {
    let fill_off = vec![(21u32, vec![]); 65_537];
    let err = CheckedProxyGraphics::decode_checked(&stream(&fill_off)).unwrap_err();
    assert_eq!(err.reason, Why::TooManyRecords);
    let at_cap = vec![(21u32, vec![]); 65_536];
    assert_eq!(
        CheckedProxyGraphics::decode_checked(&stream(&at_cap))
            .unwrap()
            .records
            .len(),
        65_536
    );
    let too_many = CheckedProxyGraphics {
        records: vec![Rec::FillOff; 65_537],
    };
    assert_eq!(
        too_many.encode_checked().unwrap_err().reason,
        Why::TooManyRecords
    );
}

#[test]
fn stream_over_1_mib_is_typed_error() {
    let big = stream(&[(99, vec![0; 1 << 20])]);
    let err = CheckedProxyGraphics::decode_checked(&big).unwrap_err();
    assert_eq!(err.reason, Why::TooLarge);
}

#[test]
fn transform_nesting_over_16_is_typed_error() {
    let identity = f64s(&[
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ]);
    let nest = |n: usize, kind: u32| {
        let mut records: Vec<(u32, Vec<u8>)> = (0..n).map(|_| (kind, identity.clone())).collect();
        records.extend((0..n).map(|_| (31u32, vec![])));
        stream(&records)
    };
    for kind in [29, 30] {
        CheckedProxyGraphics::decode_checked(&nest(16, kind)).unwrap();
        let err = CheckedProxyGraphics::decode_checked(&nest(17, kind)).unwrap_err();
        assert_eq!(err.reason, Why::TransformNesting);
        assert_eq!(err.record_index, Some(16));
    }
    // pops make room again
    let mut records: Vec<(u32, Vec<u8>)> = Vec::new();
    for _ in 0..40 {
        records.push((29, identity.clone()));
        records.push((31, vec![]));
    }
    CheckedProxyGraphics::decode_checked(&stream(&records)).unwrap();
}

fn proxy_entity_with(graphics: &[u8]) -> EntityType {
    use acadrust::entities::EntityCommon;
    use acadrust::entities::{ExtendedEntity, ExtendedEntityData, ProxyEntityData};
    use acadrust::objects::ProxyPayload;
    EntityType::Extended(Box::new(ExtendedEntity {
        common: EntityCommon::new(),
        data: ExtendedEntityData::Proxy(ProxyEntityData {
            proxy_id: 498,
            class_id: 500,
            dxf_subclass: String::new(),
            version: 0,
            dwg_version: 0,
            maintenance_version: 0,
            from_dxf: false,
            graphics: ProxyPayload::from_bytes(graphics),
            payload: ProxyPayload::default(),
            text_payload: ProxyPayload::default(),
            object_ids: vec![],
            dxf_data: Vec::new(),
        }),
    }))
}

#[test]
fn graphics_reachable_for_every_entity_class() {
    use acadrust::entities::{Line, UnknownEntity};
    let bytes = stream(&[(12, f64s(&[0., 0., 0., 1., 0., 0.])), (31, vec![])]);
    let expect = vec![
        Rec::Command(Cmd::XLine([v(0., 0., 0.), v(1., 0., 0.)])),
        Rec::Command(Cmd::PopTransform),
    ];

    // ACAD_PROXY_ENTITY: the payload of the proxy data
    let proxy = proxy_entity_with(&bytes);
    assert_eq!(proxy.proxy_graphics_bytes().as_deref(), Some(&bytes[..]));
    assert_eq!(
        proxy.checked_proxy_graphics().unwrap().unwrap().records,
        expect
    );

    // a proxy that only has the common graphic data (DXF 92/310)
    let mut proxy = proxy_entity_with(&[]);
    proxy.common_mut().extras_mut().graphic_data = Some(bytes.clone());
    assert_eq!(
        proxy.checked_proxy_graphics().unwrap().unwrap().records,
        expect
    );

    // a native entity, an unknown entity and an AEC wrapper keep it in the common data
    let mut line = EntityType::Line(Line::new());
    line.common_mut().extras_mut().graphic_data = Some(bytes.clone());
    assert_eq!(
        line.checked_proxy_graphics().unwrap().unwrap().records,
        expect
    );
    let mut unknown = EntityType::Unknown(Box::new(UnknownEntity::new("CUSTOM")));
    unknown.common_mut().extras_mut().graphic_data = Some(bytes.clone());
    assert_eq!(
        unknown.checked_proxy_graphics().unwrap().unwrap().records,
        expect
    );

    // nothing saved: None, not an error; garbage saved: a typed error
    assert!(EntityType::Line(Line::new())
        .checked_proxy_graphics()
        .is_none());
    assert!(EntityType::Line(Line::new())
        .proxy_graphics_bytes()
        .is_none());
    let mut bad = EntityType::Line(Line::new());
    bad.common_mut().extras_mut().graphic_data = Some(vec![1, 2, 3]);
    bad.checked_proxy_graphics().unwrap().unwrap_err();
}

#[test]
#[expect(clippy::let_underscore_must_use, reason = "only a panic fails this test")]
fn mutated_streams_never_panic() {
    // the deterministic stand-in for a fuzz corpus: every byte of a stream with each new record flipped
    let mut mesh = u32s(&[1, 2]);
    mesh.extend(f64s(&[0.; 6]));
    let mut shell = u32s(&[3]);
    shell.extend(f64s(&[0.; 9]));
    shell.extend(u32s(&[4, 3, 0, 1, 2]));
    let seeds = vec![
        stream(&[
            (8, mesh),
            (9, shell),
            (12, f64s(&[0.; 6])),
            (13, f64s(&[1.; 6])),
            (28, vec![]),
            (31, vec![]),
            (26, vec![1, 2, 3, 4]),
        ]),
        stream(&[
            (29, f64s(&[0.; 16])),
            (30, f64s(&[0.; 16])),
            (33, vec![4, 0, 0, 0, 0x80, 0x50, 0, 0]),
        ]),
    ];
    for seed in &seeds {
        for at in 0..seed.len() {
            for flip in [0x01u8, 0x80, 0xFF] {
                let mut bytes = seed.clone();
                bytes[at] ^= flip;
                if let Ok(decoded) = CheckedProxyGraphics::decode_checked(&bytes) {
                    let _: Result<_, _> = decoded.encode_checked();
                }
            }
        }
        for cut in 0..seed.len() {
            let _: Result<_, _> = CheckedProxyGraphics::decode_checked(&seed[..cut]);
        }
    }
}
