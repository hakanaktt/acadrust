//! A spiral group keeps the spiral definition its record stores (#1346).

#![cfg_attr(feature = "civil", expect(clippy::string_slice, reason = "a test that cuts a character fails, as an index or an unwrap does"))]
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetEntity;
use acadrust::classes::aec::civil::{AlignmentElementKind, SpiralShape};
use acadrust::types::DxfVersion;

/// A04-SCS-SS: a free spiral-curve-spiral of clothoids, then a free
/// spiral-spiral (handle 70AE, AC1032).
const A04: &[&str] = &[
    "be40c09c2baa38013801000003000000a400000024000000333333333340af406666666666409f400000000000000000",
    "00000000000000000000000000000000000000000000f03f000000000000f03f00000000000000000000000000000000",
    "9a9999999999c93f000000000000f03f000000000000000041006500630063004400620041006c00690067006e006d00",
    "65006e0074002000280041006500630063004c0061006e00640031003300300029000000840000000600000005000000",
    "000000000040af400000000000409f4000000000000000000000000000a0b1400000000000409f400000000000000000",
    "0000000000a0b1400000000000a0a3400000000000000000000000000040af400000000000a0a3400000000000000000",
    "000000000040af400000000000409f4000000000000000000800000015000000ab400010eaa12a0a84022f81082a0240",
    "880005a040f7c52e49b595984c800000000000000000000000000000002407480d03880a0a0080800020490190400000",
    "0000040af400000000000409f40000000000020b0400000000000409f400040400010248120882800000000070582000",
    "0000000010502000000000003058a000000000001050a000202000081240d058000000000282c5000000000002828900",
    "000000000282c5000000000002828d00040100004080000000000003c2fc000000000000f0bf404000000000000f0bf9",
    "04405020000400000000000000004040000000000000181000000000000004040010040001020000000000000f0bf000",
    "0000000003c2fd010000000000003c2fd084150240c00010000000000000000101000000000000004040aa9018000000",
    "000000594090940000000000000040000000000000021006666666666661040337333333333041003333333333331140",
    "19999999999985100cdcccccccccc14400cccccccccccc5501014090240a40c5f022208200ca00c600c6009200da00e0",
    "008200d800d200ce00dc00da00ca00dc00e80128ec2004000cc00e400ca00ca004000e600e000d200e400c200d8005a0",
    "0c600ea00e400ec00ca005a00e600e000d200e400c200d8004000c200dc00c8004000c2004000cc00e400ca00ca00400",
    "0e600e000d200e400c200d8005a00e600e000d200e400c200d8004000c400ca00e800ee00ca00ca00dc004000cc00d20",
    "0f000ca00c8004000d800d200dc00ca00e60085208018001a001680298021802980168029802980555555555555554d4",
    "0d5110405270ad5270ad40524b4c50",
];

/// B13-26-SINE: the same spiral-curve-spiral of sine half-wave spirals
/// (handle 7121, AC1032).
const B13: &[&str] = &[
    "be40c09c486a38013801000003000000a400000024000000666666660664d940333333333370a7400000000000000000",
    "00000000000000000000000000000000000000000000f03f000000000000f03f00000000000000000000000000000000",
    "9a9999999999c93f000000000000f03f000000000000000041006500630063004400620041006c00690067006e006d00",
    "65006e0074002000280041006500630063004c0061006e00640031003300300029000000840000000600000005000000",
    "000000000064d940000000000070a74000000000000000000000000000d4d940000000000070a7400000000000000000",
    "0000000000d4d9400000000000f0a8400000000000000000000000000064d9400000000000f0a8400000000000000000",
    "000000000064d940000000000070a74000000000000000000800000015000000ab400010eaa12a0a84022f81082a0240",
    "880005a041165f34a0613d3ee2800000000000000000000000000000002407480d03880a060080800020490190300000",
    "0000064d940000000000070a740000000000084d940000000000070a7400040400010248120700000000005a6ca00000",
    "0000007853a000000000006a6ca00000000000785420008020000810000000000000785f8000000000001e17e8080000",
    "00000001e17f20680a040080800000000000000008080000000000000302000000000000008081552030000000000000",
    "b28120a8000000000000008066e666666666042013533333333321280333333333333052020281204814818be0444104",
    "0194018c018c012401b401c0010401b001a4019c01b801b4019401b801d0024e90400c000d0009c01cc0080019801c80",
    "1940194008001cc01c001a401c8018401b000b4018c01d401c801d8019400b401cc01c001a401c8018401b0008001dc0",
    "1a401d001a0008001cc01a401b80194008001a0018401b0019800b401dc018401d80194008001cc01c001a401c801840",
    "1b001cc010b4200310033002d00320036002d00530049004e004500aaaaaaaaa9405a88820293890293890202925a628",
    "7f",
];

fn alignment(hex: &[&str]) -> ToolsetEntity {
    let hex = hex.concat();
    ToolsetEntity {
        dxf_name: "AECC_ALIGNMENT".into(),
        cpp_class_name: "AeccDbAlignment".into(),
        profiles: Vec::new(),
        dwg_type_code: 0,
        // The captures come without their handle-stream size; the element
        // walk only needs the main stream to reach past the elements.
        dwg_handle_bits: 8,
        dwg_source_version: Some(DxfVersion::AC1032),
        raw_dwg_data: Some((0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()),
        raw_dxf_codes: None,
        fields: Vec::new(),
        preview: Vec::new(),
    }
}

fn scs(hex: &[&str]) -> AlignmentElementKind {
    let elements = alignment(hex).alignment_elements().expect("an alignment");
    elements
        .into_iter()
        .map(|e| e.kind)
        .find(|k| matches!(k, AlignmentElementKind::FreeSpiralCurveSpiral { .. }))
        .expect("a spiral-curve-spiral")
}

#[test]
fn a_spiral_curve_spiral_keeps_its_spiral_definition() {
    let AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, radius, spiral_out, shape } = scs(A04) else { panic!("expected AlignmentElementKind::FreeSpiralCurveSpiral") };
    assert_eq!((spiral_in, radius, spiral_out, shape), (32.0, 128.0, 32.0, SpiralShape::Clothoid));
    let AlignmentElementKind::FreeSpiralCurveSpiral { spiral_in, radius, spiral_out, shape } = scs(B13) else { panic!("expected AlignmentElementKind::FreeSpiralCurveSpiral") };
    assert_eq!((spiral_in, radius, spiral_out, shape), (32.0, 128.0, 32.0, SpiralShape::SineHalfWave));
}

#[test]
fn an_unknown_definition_reads_as_itself() {
    assert_eq!(SpiralShape::Other(264).code(), 264);
    assert!(!SpiralShape::Other(1_048_832).solved());
    assert!(SpiralShape::Clothoid.solved());
}


/// B13 with the definition code of its spirals (at bit 3919) changed.
fn b13_as(code: i32) -> ToolsetEntity {
    let mut data = alignment(B13);
    let bytes = data.raw_dwg_data.as_mut().unwrap();
    let bit = |i: usize, set: bool, bytes: &mut Vec<u8>| {
        let mask = 0x80 >> (i % 8);
        if set { bytes[i / 8] |= mask } else { bytes[i / 8] &= !mask }
    };
    for (i, byte) in code.to_le_bytes().into_iter().enumerate() {
        for b in 0..8 {
            bit(3919 + 2 + 8 * i + b, byte & (0x80 >> b) != 0, bytes);
        }
    }
    data
}

/// The stations of a spiral-curve-spiral's ends follow from its own shape
/// (#1898): each was drawn as the clothoid, 186.8510 and 319.3819.
#[test]
fn a_spiral_curve_spiral_is_drawn_in_its_own_shape() {
    for (shape, ts, st) in [
        (SpiralShape::Clothoid, 0.0, 0.0),
        (SpiralShape::SineHalfWave, -53.7, 156.1),
        (SpiralShape::JapaneseCubic, -110.8, 103.3),
        (SpiralShape::Bloss, 50.8, 50.8),
        (SpiralShape::CubicParabola, -135.5, 127.0),
        (SpiralShape::Sinusoidal, 77.7, 77.7),
        (SpiralShape::Biquadratic, 63.7, 63.7),
    ] {
        let data = b13_as(shape.code());
        let points = data.alignment_geometry_points();
        let at = |name: &str| points.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{shape:?} has no {name}")).distance;
        assert!((at("TS") - 186.8510 - ts / 1000.0).abs() < 1.5e-4, "{shape:?} TS {}", at("TS"));
        // The X of these two is a series cut short: their curve is a few
        // tenths of a millimetre shorter than the length they are stored with.
        let within = if matches!(shape, SpiralShape::SineHalfWave | SpiralShape::JapaneseCubic) { 1e-3 } else { 1.5e-4 };
        assert!((at("ST") - 319.3819 - st / 1000.0).abs() < within, "{shape:?} ST {}", at("ST"));
    }
    let undrawn = b13_as(264);
    assert!(!undrawn.alignment_geometry_points().iter().any(|p| p.name == "TS"), "a shape not decoded is not drawn as another");
}
