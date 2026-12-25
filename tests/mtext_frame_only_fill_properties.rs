//! A frame-only MTEXT (background flags 0x10: the text frame, no fill) has two
//! layouts in an R2018 DWG: AutoCAD's, with no fill properties after the flags,
//! and one with the scale, colour and transparency (some BricsCAD records, which
//! BricsCAD refuses to open without them).
//!
//! A new frame-only MTEXT is written in AutoCAD's layout (the #142 case: AutoCAD
//! rejects the other); one read in the other layout is written back in it.

use acadrust::entities::{EntityType, MText};
use acadrust::types::{Color, DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn frame_only(with_payload: bool) -> MText {
    let mut mtext = MText::with_value("frame", Vector3::new(-99.4, 2205.1, 0.0));
    mtext.height = 2.5;
    mtext.rectangle_width = 40.0;
    mtext.background_fill_flags = 0x10;
    mtext.background_scale = 2.0;
    mtext.background_color = Color::Index(4);
    mtext.frame_fill_properties = with_payload;
    mtext
}

fn after_dwg_save(mtext: MText) -> MText {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let handle = doc.add_entity(EntityType::MText(Box::new(mtext))).unwrap();
    let bytes = DwgWriter::write_to_vec(&doc).expect("write dwg");
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().expect("read dwg");
    match back.get_entity(handle) {
        Some(EntityType::MText(m)) => (**m).clone(),
        other => panic!("MTEXT lost, read {other:?}"),
    }
}

#[test]
fn a_new_frame_only_mtext_has_no_fill_properties() {
    let m = after_dwg_save(frame_only(false));
    assert_eq!(m.background_fill_flags, 0x10);
    assert!(!m.frame_fill_properties);
    assert_eq!(m.background_scale, 1.5, "AutoCAD layout: the default comes back");
    assert_eq!(m.background_color, Color::ByLayer);
}

#[test]
fn a_frame_only_mtext_read_with_fill_properties_keeps_them() {
    let first = after_dwg_save(frame_only(true));
    assert_eq!(first.background_fill_flags, 0x10);
    assert!(first.frame_fill_properties, "the reader took the payload layout");
    assert_eq!(first.background_scale, 2.0);
    assert_eq!(first.background_color, Color::Index(4));
    // and again: it stays in that layout
    let second = after_dwg_save(first);
    assert!(second.frame_fill_properties);
    assert_eq!(second.background_scale, 2.0);
}

#[test]
fn fill_and_window_colour_always_carry_them() {
    for flags in [0x01, 0x03, 0x11, 0x12, 0x13] {
        let mut m = frame_only(false);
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
