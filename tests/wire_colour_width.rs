//! The colour of a 3DSOLID wire is written as a bit-short by some producers
//! (the issue #129 corpus, AutoCAD) and as a bit-long by others: AC1027
//! drawings saved through ODA (adekoCAD's AD_R hinge parts) store ByLayer,
//! 256, as a full 32-bit long. Both must read; see also `tests/issue129.rs`
//! for the bit-short forms.

use acadrust::entities::acis::primitives::build_box;
use acadrust::io::dwg::dwg_stream_readers::bit_reader::DwgBitReader;
use acadrust::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
use acadrust::io::dwg::dwg_stream_readers::object_reader::entities::read_acis_entity;
use acadrust::io::dwg::dwg_stream_writers::bit_writer::DwgBitWriter;
use acadrust::io::dwg::DwgVersion;
use acadrust::types::{Color, DxfVersion, Vector3};
use acadrust::SabWriter;

const VERSIONS: [DxfVersion; 5] = [
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

/// A modeler record with two wires whose colours are written by `colour`,
/// followed by the usual tail; returns the reader and the end bit.
fn record(
    dxf_version: DxfVersion,
    bit_offset: i64,
    colour: &dyn Fn(&mut DwgBitWriter),
) -> (DwgMergedReader, i64) {
    let version = DwgVersion::from_dxf_version(dxf_version).unwrap();
    let mut writer = DwgBitWriter::new(version, dxf_version);
    for _ in 0..bit_offset {
        writer.write_bit(true);
    }
    if !version.r2013_plus(dxf_version) {
        writer.write_bit(false); // nonempty inline ACIS body
        writer.write_bit(false);
        writer.write_bit_short(2);
        writer.write_bytes(&SabWriter::write(&build_box(
            [10.0, 20.0, -5.0],
            2.0,
            3.0,
            4.0,
        )));
    }
    writer.write_bit(true); // wireframe cache
    writer.write_bit(true); // reference point
    writer.write_3bit_double(Vector3::new(10.0, 20.0, -5.0));
    writer.write_bit_long(0); // isolines
    writer.write_bit(true); // wire list
    writer.write_bit_long(2);
    for start in [0.0, 1.0] {
        writer.write_byte(2); // visible edge
        writer.write_bit_long(0); // selection marker
        colour(&mut writer);
        writer.write_bit_long(0); // ACIS index
        writer.write_bit_long(2);
        writer.write_3bit_double(Vector3::new(start, 0.0, 0.0));
        writer.write_3bit_double(Vector3::new(start + 1.0, 0.0, 0.0));
        writer.write_bit(false); // wire transform
    }
    writer.write_bit_long(0); // silhouettes
    writer.write_bit(true); // no extra ACIS body
    if version.r2007_plus() {
        writer.write_bit_long(0); // materials
    }
    if version.r2013_plus(dxf_version) {
        writer.write_bit(true);
        writer.write_bit_long(0x12345678);
        writer.write_bit_short(0x1234);
        writer.write_bit_short(0x5678);
        writer.write_bytes(&[1, 2, 3, 4, 5, 6, 7, 8]);
        writer.write_bit_long(0x87654321_u32 as i32);
    }
    let end = writer.position_in_bits();
    let main = DwgBitReader::new(writer.into_bytes(), version, dxf_version);
    let mut reader = DwgMergedReader::from_readers(main, None, None, dxf_version);
    reader.set_handle_start(end);
    reader.set_main_data_end(end);
    reader.set_position_in_bits(bit_offset);
    (reader, end)
}

fn check(
    dxf_version: DxfVersion,
    bit_offset: i64,
    colour: &dyn Fn(&mut DwgBitWriter),
    expected: Color,
) {
    let version = DwgVersion::from_dxf_version(dxf_version).unwrap();
    let (mut reader, end) = record(dxf_version, bit_offset, colour);
    let body = read_acis_entity(
        &mut reader,
        version,
        dxf_version,
        version.r2013_plus(dxf_version),
    );
    reader
        .check_error()
        .unwrap_or_else(|error| panic!("{dxf_version:?}, offset {bit_offset}: {error}"));
    assert_eq!(
        reader.position_in_bits(),
        end,
        "{dxf_version:?}, offset {bit_offset}"
    );
    assert_eq!(body.wires.len(), 2, "{dxf_version:?}");
    for (wire, start) in body.wires.iter().zip([0.0, 1.0]) {
        assert_eq!(wire.color, expected, "{dxf_version:?}");
        assert_eq!(wire.acis_index, 0, "{dxf_version:?}");
        assert_eq!(
            wire.points,
            vec![
                Vector3::new(start, 0.0, 0.0),
                Vector3::new(start + 1.0, 0.0, 0.0)
            ],
            "{dxf_version:?}"
        );
    }
}

#[test]
fn bit_long_bylayer_wire_colour_reads_from_r2004() {
    for dxf_version in VERSIONS {
        for bit_offset in 0..8 {
            check(
                dxf_version,
                bit_offset,
                &|w| w.write_bit_long(256),
                Color::ByLayer,
            );
        }
    }
}

#[test]
fn full_width_bit_long_wire_colours_read_from_r2004() {
    for dxf_version in VERSIONS {
        for (value, expected) in [
            (0, Color::ByBlock),
            (7, Color::Index(7)),
            (256, Color::ByLayer),
        ] {
            check(
                dxf_version,
                3,
                &|w| {
                    w.write_2bits(0);
                    w.write_raw_long(value);
                },
                expected,
            );
        }
    }
}

/// The bit-short forms of issue #129 keep reading in the same records.
#[test]
fn bit_short_wire_colours_still_read() {
    for dxf_version in VERSIONS {
        check(dxf_version, 5, &|w| w.write_bit_short(256), Color::ByLayer);
        check(
            dxf_version,
            5,
            &|w| {
                w.write_2bits(0);
                w.write_raw_short(256);
            },
            Color::ByLayer,
        );
    }
}
