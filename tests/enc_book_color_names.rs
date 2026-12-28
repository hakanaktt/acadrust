//! An R2004+ entity colour (ENC) that refers to a colour-book colour (flag
//! 0x4000) can carry a colour name and a book name, flagged by bits 0x0100 and
//! 0x0200 of the colour word, the way the CMC colour byte flags them with `& 1`
//! and `& 2`. Reading the colour without them puts every later field of the
//! entity early: the record runs past its end and a failsafe read drops it, or
//! it decodes to wrong values.
//!
//! The records are built here, field by field, in the order the reader expects,
//! and copied into a drawing written by acadrust.

use std::io::Cursor;
use std::sync::Arc;

use acadrust::entities::{EntityType, Line, RawRecord, Text};
use acadrust::io::dwg::dwg_reference_type::DwgReferenceType;
use acadrust::io::dwg::dwg_stream_writers::DwgMergedWriter;
use acadrust::io::dwg::{DwgReadOptions, DwgVersion};
use acadrust::types::{Color, DxfVersion, Handle, LineWeight, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};

/// Complex colour plus AcDbColor reference: a colour-book colour.
const BOOK_COLOR: u16 = 0x8000 | 0x4000;
/// A colour name follows the colour word.
const COLOR_NAME: u16 = 0x0100;
/// A book name follows the colour word (after the colour name, if any).
const BOOK_NAME: u16 = 0x0200;
/// The colour index the word carries besides its flags.
const INDEX: u16 = 5;
/// The AcDbColor object the entity refers to (absent from the drawing).
const COLOR_OBJECT: u64 = 0x7FF0;
/// The TEXT entity's value, read from the same stream as the names.
const VALUE: &str = "Value";

const R2007_PLUS: [DxfVersion; 4] = [
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

/// Which names follow the colour word.
const NAME_FLAGS: [u16; 3] = [COLOR_NAME | BOOK_NAME, COLOR_NAME, BOOK_NAME];

/// Where a record stores the names.
#[derive(Clone, Copy, Debug)]
enum Names {
    /// As variable text: in the main stream before R2007, in the string
    /// stream from R2007 on.
    Text,
    /// An R2007+ record without a string stream (one with no other text),
    /// with the names as 8-bit text in the main stream.
    InlineBytes,
}

/// The entity a record holds.
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// A LINE from [`START`] to [`END`].
    Line,
    /// A TEXT at [`START`] whose value is [`VALUE`]: in R2007+ the value
    /// follows the names in the string stream.
    Text,
}

const START: Vector3 = Vector3::new(5.0, 6.0, 0.0);
const END: Vector3 = Vector3::new(7.0, 8.0, 0.0);

/// The handles a record refers to.
struct Refs {
    handle: Handle,
    layer: Handle,
    style: Handle,
}

/// A record of `kind` whose colour word is `word`, followed by the names the
/// word flags (none when its low 13 bits are a colour index, 0 to 257),
/// stored as `names` says.
fn record(version: DxfVersion, word: u16, names: Names, kind: Kind, refs: &Refs) -> RawRecord {
    let mut w = DwgMergedWriter::new(DwgVersion::from_dxf_version(version).unwrap(), version);
    w.write_object_type(match kind {
        Kind::Line => 19,
        Kind::Text => 1,
    });
    if version < DxfVersion::AC1024 {
        w.save_position_for_size();
    }
    w.main_mut().write_handle_undefined(refs.handle.value());
    w.write_bit_short(0); // no EED
    w.write_bit(false); // no graphics
    w.write_2bits(2); // model space
    w.write_bit_long(0); // no reactors
    w.write_bit(true); // no extension dictionary
    if version >= DxfVersion::AC1027 {
        w.write_bit(false); // no data-store data
    }
    w.write_bit_short(word as i16);
    for (flag, name) in [(COLOR_NAME, "Name"), (BOOK_NAME, "Book")] {
        if word & flag == 0 || word & 0x1FFF <= 257 {
            continue;
        }
        match names {
            Names::Text => w.write_variable_text(name),
            Names::InlineBytes => {
                w.main_mut().write_bit_short(name.len() as i16);
                w.main_mut().write_bytes(name.as_bytes());
            }
        }
    }
    w.write_handle(DwgReferenceType::HardPointer, COLOR_OBJECT);
    w.write_bit_double(1.0); // linetype scale
    w.write_2bits(0); // ByLayer linetype
    if version >= DxfVersion::AC1021 {
        w.write_2bits(0); // ByLayer material
        w.write_byte(0); // shadow flags
    }
    w.write_2bits(0); // ByLayer plot style
    if version >= DxfVersion::AC1024 {
        for _ in 0..3 {
            w.write_bit(false); // no visual style
        }
    }
    w.write_bit_short(0); // visible
    w.write_byte(LineWeight::ByLayer.to_dwg_index());
    w.write_handle(DwgReferenceType::HardPointer, refs.layer.value());
    match kind {
        Kind::Line => {
            w.write_bit(true); // Z coordinates are zero
            w.write_raw_double(START.x);
            w.write_bit_double_with_default(END.x, START.x);
            w.write_raw_double(START.y);
            w.write_bit_double_with_default(END.y, START.y);
            w.write_bit_thickness(0.0);
            w.write_bit_extrusion(Vector3::UNIT_Z);
        }
        Kind::Text => {
            w.write_byte(0xFF); // no optional fields
            w.write_raw_double(START.x);
            w.write_raw_double(START.y);
            w.write_bit_extrusion(Vector3::UNIT_Z);
            w.write_bit_thickness(0.0);
            w.write_raw_double(2.5); // height
            w.write_variable_text(VALUE);
            w.write_handle(DwgReferenceType::HardPointer, refs.style.value());
        }
    }
    let data = w.merge();
    let handle_bits = data.len() as i64 * 8 - w.handle_start_bits();
    RawRecord {
        data,
        handle_bits,
        version,
    }
}

/// Writes a drawing whose one entity is that record and reads it back
/// failsafe: the entity as read, if it was kept, and the diagnostics that
/// name its record.
fn read_back(
    version: DxfVersion,
    word: u16,
    names: Names,
    kind: Kind,
) -> (Option<EntityType>, Vec<String>) {
    let mut document = CadDocument::with_version(version);
    let entity = match kind {
        Kind::Line => EntityType::Line(Line::from_points(START, END)),
        Kind::Text => EntityType::Text(Box::new(Text::with_value(VALUE, START))),
    };
    let handle = document.add_entity(entity).unwrap();
    let refs = Refs {
        handle,
        layer: document.layers.get("0").unwrap().handle,
        style: document.text_styles.get("Standard").unwrap().handle,
    };
    let mut entity = document.get_entity(handle).unwrap().clone();
    entity.common_mut().raw_record = Some(Arc::new(record(version, word, names, kind, &refs)));
    document
        .replace_entity_arc(handle, Arc::new(entity))
        .unwrap();
    let bytes = DwgWriter::write_to_vec(&document).unwrap();
    let outcome =
        DwgReader::from_stream_with_options(Cursor::new(bytes), DwgReadOptions::failsafe())
            .read_with_stats()
            .unwrap();
    let entity = outcome
        .document
        .entities()
        .find(|e| e.common().handle == handle)
        .cloned();
    let diagnostics = outcome
        .stats
        .diagnostics
        .iter()
        .filter(|d| d.record_handle == Some(handle.value()))
        .map(|d| d.message.clone())
        .collect();
    (entity, diagnostics)
}

/// The entity was kept whole: its geometry (and a TEXT's value), its colour
/// `color`, its colour-book reference, and no diagnostic.
fn assert_read(version: DxfVersion, word: u16, names: Names, kind: Kind, color: Color) {
    let case = format!("{version:?} {kind:?} word {word:#06x} {names:?}");
    let (entity, diagnostics) = read_back(version, word, names, kind);
    assert!(diagnostics.is_empty(), "{case}: {diagnostics:?}");
    let entity = entity.unwrap_or_else(|| panic!("{case}: the entity was left out"));
    match (&entity, kind) {
        (EntityType::Line(line), Kind::Line) => {
            assert_eq!((line.start, line.end), (START, END), "{case}");
        }
        (EntityType::Text(text), Kind::Text) => {
            assert_eq!(text.value, VALUE, "{case}");
            assert_eq!(text.insertion_point, START, "{case}");
        }
        _ => panic!("{case}: read as another entity type"),
    }
    assert_eq!(entity.common().color, color, "{case}");
    assert_eq!(
        entity.common().color_book_handle(),
        Some(Handle::new(COLOR_OBJECT)),
        "{case}"
    );
}

/// Every named book colour, for `kinds` in `versions`, with the names stored
/// as `names`. Index 2 is the lowest that leaves a colour-name word (0x0102)
/// clear of the colour indexes ByLayer (0x0100) and None (0x0101).
fn assert_named(versions: &[DxfVersion], kinds: &[Kind], names: Names) {
    for &version in versions {
        for &kind in kinds {
            for flags in NAME_FLAGS {
                for index in [2, INDEX] {
                    let word = BOOK_COLOR | flags | index;
                    assert_read(version, word, names, kind, Color::from_index(index as i16));
                }
            }
        }
    }
}

/// A book colour whose index field is a colour index carries no names and
/// reads as it always did: an index (5), ByLayer (0x0100, the bit that also
/// flags a colour name) and None (0x0101).
#[test]
fn a_book_color_with_a_color_index_reads_as_before() {
    let cases = [
        (INDEX, Color::from_index(INDEX as i16)),
        (0x0100, Color::ByLayer),
        (0x0101, Color::None),
    ];
    for version in [DxfVersion::AC1018].into_iter().chain(R2007_PLUS) {
        for kind in [Kind::Line, Kind::Text] {
            for (index, color) in cases {
                assert_read(version, BOOK_COLOR | index, Names::Text, kind, color);
            }
        }
    }
}

#[test]
fn r2004_book_color_names_in_the_main_stream_are_read() {
    assert_named(
        &[DxfVersion::AC1018],
        &[Kind::Line, Kind::Text],
        Names::Text,
    );
}

#[test]
fn r2007_book_color_names_in_the_string_stream_are_read() {
    assert_named(&R2007_PLUS, &[Kind::Line, Kind::Text], Names::Text);
}

/// Only a record with no other text has no string stream: a TEXT's value would
/// give it one.
#[test]
fn r2007_book_color_names_inline_without_a_string_stream_are_read() {
    assert_named(&R2007_PLUS, &[Kind::Line], Names::InlineBytes);
}
