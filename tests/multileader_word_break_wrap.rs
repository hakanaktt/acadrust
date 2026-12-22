//! The text of a multileader read from a file wraps at its stored width
//! only when the file says word break is on (context group code 295).
//! AutoCAD keeps the lines of such text when it is off, however narrow the
//! width (group 43) is.

use std::io::Cursor;

use acadrust::entities::{EntityType, MultiLeader};
use acadrust::types::Vector3;
use acadrust::{CadDocument, DxfReader, DxfWriter};

/// The wrap width of the MTEXT a multileader explodes to, after the
/// multileader went through a DXF file with a text width of 3.
fn wrap_width_after_dxf(word_break: bool) -> f64 {
    let mut doc = CadDocument::new();
    let mut leader = MultiLeader::with_text(
        "AAAA BBBB CCCC",
        Vector3::new(3.0, 3.0, 0.0),
        vec![Vector3::ZERO, Vector3::new(2.0, 2.0, 0.0)],
    );
    leader.context.text_width = 3.0;
    leader.context.word_break = word_break;
    doc.add_entity(EntityType::MultiLeader(Box::new(leader)))
        .unwrap();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    let (leader, read) = back
        .entities()
        .find_map(|entity| match entity {
            EntityType::MultiLeader(read) => Some((entity, read)),
            _ => None,
        })
        .expect("the multileader comes back");
    assert_eq!(read.context.word_break, word_break);
    assert_eq!(read.context.text_width, 3.0);
    leader
        .explode()
        .iter()
        .find_map(|part| match part {
            EntityType::MText(mtext) => Some(mtext.rectangle_width),
            _ => None,
        })
        .expect("the text of the multileader")
}

#[test]
fn text_read_with_word_break_off_has_no_wrap_width() {
    assert_eq!(wrap_width_after_dxf(false), 0.0);
}

#[test]
fn text_read_with_word_break_on_wraps_at_the_stored_width() {
    assert_eq!(wrap_width_after_dxf(true), 3.0);
}
