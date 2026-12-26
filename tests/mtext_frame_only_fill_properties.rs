//! A frame-only MTEXT (background flags 0x10: the text frame, no fill) has two layouts in an R2018 DWG: with the scale,
//! colour and transparency after the flags, and without them. AutoCAD goes by the file's maintenance version, the word
//! at 0x3C of the file header, which AutoCAD 2025 writes as 328 (its $ACADMAINTVER): from 2 on it expects them, and with
//! 0 or 1 it does not. A record in the other layout makes it refuse the drawing. The files written here had a 0 there,
//! so a frame could only be written without its scale, and one AutoCAD had made was refused when it was written back.

use acadrust::entities::{EntityType, MText};
use acadrust::types::{Color, DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, Handle};
use std::io::Cursor;

/// Written before the maintenance version was: a frame without its scale, in a file with 0 at 0x3C.
const OLD_LAYOUT: &[u8] = include_bytes!("fixtures/mtext-frame/frame-without-scale.dwg");

fn frame_only() -> MText {
    let mut mtext = MText::with_value("frame", Vector3::new(-99.4, 2205.1, 0.0));
    mtext.height = 2.5;
    mtext.rectangle_width = 40.0;
    mtext.background_fill_flags = 0x10;
    mtext.background_scale = 2.0;
    mtext.background_color = Color::Index(4);
    mtext
}

fn read(bytes: &[u8]) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read dwg")
}

fn saved(mtext: MText, version: DxfVersion) -> (Vec<u8>, Handle) {
    let mut doc = CadDocument::with_version(version);
    let handle = doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    (DwgWriter::write_to_vec(&doc).expect("write dwg"), handle)
}

fn text(doc: &CadDocument, handle: Handle) -> MText {
    match doc.get_entity(handle) {
        Some(EntityType::MText(m)) => (**m).clone(),
        other => panic!("MTEXT lost, read {other:?}"),
    }
}

fn after_dwg_save(mtext: MText) -> MText {
    let (bytes, handle) = saved(mtext, DxfVersion::AC1032);
    text(&read(&bytes), handle)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[test]
fn an_r2018_file_says_its_maintenance_version() {
    let (bytes, _) = saved(frame_only(), DxfVersion::AC1032);
    assert_eq!((word(&bytes, 0x3C), word(&bytes, 0x40)), (328, 328));
}

#[test]
fn an_older_file_has_none() {
    for version in [DxfVersion::AC1018, DxfVersion::AC1024, DxfVersion::AC1027] {
        let (bytes, _) = saved(MText::new(), version);
        assert_eq!(
            (word(&bytes, 0x3C), word(&bytes, 0x40)),
            (0, 0),
            "{version:?}"
        );
    }
}

#[test]
fn a_new_frame_only_mtext_keeps_its_scale() {
    let m = after_dwg_save(frame_only());
    assert_eq!(m.background_fill_flags, 0x10);
    assert!(m.frame_fill_properties, "the layout of the file's version");
    assert_eq!(m.background_scale, 2.0);
    assert_eq!(m.background_color, Color::Index(4));
}

#[test]
fn a_frame_only_mtext_read_with_fill_properties_keeps_them() {
    let second = after_dwg_save(after_dwg_save(frame_only()));
    assert_eq!(second.background_fill_flags, 0x10);
    assert!(second.frame_fill_properties);
    assert_eq!(second.background_scale, 2.0);
}

/// The stored record is not copied into a file of the newer maintenance version: the frame would be in the old layout.
#[test]
fn a_frame_in_the_old_layout_is_written_in_the_new_one() {
    let old = read(OLD_LAYOUT);
    let handle = old
        .entities()
        .find(|e| matches!(e, EntityType::MText(_)))
        .expect("the fixture's text")
        .common()
        .handle;
    assert_eq!(word(OLD_LAYOUT, 0x3C), 0);
    assert!(!text(&old, handle).frame_fill_properties);

    let bytes = DwgWriter::write_to_vec(&old).unwrap();
    let m = text(&read(&bytes), handle);
    assert_eq!(m.background_fill_flags, 0x10);
    assert!(m.frame_fill_properties, "the record was copied as it was");
    assert_eq!(m.background_scale, 1.5);
    assert_eq!(m.value, "frame");
}

#[test]
fn fill_and_window_colour_always_carry_them() {
    for flags in [0x01, 0x03, 0x11, 0x12, 0x13] {
        let mut m = frame_only();
        m.background_fill_flags = flags;
        let back = after_dwg_save(m);
        assert_eq!(back.background_fill_flags, flags, "flags {flags:#x}");
        assert_eq!(back.background_scale, 2.0, "flags {flags:#x}");
    }
}

#[test]
fn standalone_window_colour_preserves_non_annotative_dynamic_columns() {
    let mut text = MText::with_value("column", Vector3::new(1.0, 2.0, 0.0));
    text.background_fill_flags = 0x02;
    text.is_annotative = false;
    text.column_data.column_type = 2;
    text.column_data.column_count = 1;
    text.column_data.auto_height = false;
    text.column_data.width = 40.0;
    text.column_data.gutter = 2.5;
    text.column_data.heights = vec![30.0];
    let expected = text.column_data.clone();
    for _ in 0..2 {
        text = after_dwg_save(text);
        assert_eq!(text.background_fill_flags, 0x02);
        assert!(!text.is_annotative);
        assert_eq!(text.column_data, expected);
    }
}
