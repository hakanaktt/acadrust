//! The current linetype ($CELTYPE) and multiline style ($CMLSTYLE) of a drawing
//! are names in a DXF and handles in a DWG header. The DWG writer resolved the
//! names of the current layer, text style and dimension style and left these
//! two alone, so a drawing read from a DXF, or one whose name was set in code,
//! was saved with ByLayer and Standard current. The DWG reader gave no name
//! for the multiline style either.

use std::io::Cursor;

use acadrust::objects::{MLineStyle, ObjectType};
use acadrust::tables::LineType;
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

const VERSIONS: [DxfVersion; 4] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1024,
    DxfVersion::AC1032,
];

/// A document with a linetype DASHED2 and a multiline style WALLS, neither
/// current. Returns their handles too.
fn document(version: DxfVersion) -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(version);
    let mut linetype = LineType::new("DASHED2");
    linetype.handle = doc.allocate_handle();
    let linetype_handle = linetype.handle;
    doc.line_types.add(linetype).expect("a new linetype");

    let dictionary = doc.header.acad_mlinestyle_dict_handle;
    let mut style = MLineStyle::standard();
    style.name = "WALLS".to_string();
    style.handle = doc.allocate_handle();
    style.owner = dictionary;
    let style_handle = style.handle;
    match doc.objects.get_mut(&dictionary) {
        Some(ObjectType::Dictionary(d)) => d.add_entry("WALLS", style_handle),
        other => panic!("ACAD_MLINESTYLE is {other:?}"),
    }
    doc.objects
        .insert(style_handle, ObjectType::MLineStyle(style));
    (doc, linetype_handle, style_handle)
}

fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("write DWG");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("read DWG")
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().expect("write DXF");
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF")
}

/// The current linetype and multiline style by the handles of the header.
fn current(doc: &CadDocument) -> (String, String) {
    let linetype = doc
        .line_types
        .iter()
        .find(|l| l.handle == doc.header.current_linetype_handle)
        .map_or_else(String::new, |l| l.name.clone());
    let style = match doc.objects.get(&doc.header.current_multiline_style_handle) {
        Some(ObjectType::MLineStyle(s)) => s.name.clone(),
        _ => String::new(),
    };
    (linetype, style)
}

#[test]
fn names_set_in_the_header_are_current_in_a_dwg() {
    for version in VERSIONS {
        let (mut doc, _, _) = document(version);
        doc.header.current_linetype_name = "DASHED2".to_string();
        doc.header.multiline_style = "walls".to_string();
        let read = through_dwg(&doc);
        assert_eq!(
            current(&read),
            ("DASHED2".to_string(), "WALLS".to_string()),
            "{version:?}"
        );
    }
}

#[test]
fn a_dxf_saved_as_dwg_keeps_them_current() {
    for version in VERSIONS {
        let (mut doc, _, _) = document(version);
        doc.header.current_linetype_name = "DASHED2".to_string();
        doc.header.multiline_style = "WALLS".to_string();
        let from_dxf = through_dxf(&doc);
        assert_eq!(from_dxf.header.current_linetype_name, "DASHED2");
        assert_eq!(from_dxf.header.multiline_style, "WALLS");
        assert_eq!(
            current(&through_dwg(&from_dxf)),
            ("DASHED2".to_string(), "WALLS".to_string()),
            "{version:?}"
        );
    }
}

#[test]
fn a_dwg_saved_as_dxf_keeps_the_multiline_style_current() {
    for version in VERSIONS {
        let (mut doc, _, style) = document(version);
        doc.header.current_multiline_style_handle = style;
        let read = through_dwg(&doc);
        assert_eq!(read.header.multiline_style, "WALLS", "read, {version:?}");
        assert_eq!(
            through_dxf(&read).header.multiline_style,
            "WALLS",
            "as DXF, {version:?}"
        );
    }
}

/// Guard: a handle set without its name is not taken back to the default
/// name's entry, as for the layer and the other styles.
#[test]
fn a_handle_set_without_its_name_stays_current() {
    for version in VERSIONS {
        let (mut doc, linetype, style) = document(version);
        doc.header.current_linetype_handle = linetype;
        doc.header.current_multiline_style_handle = style;
        assert_eq!(
            current(&through_dwg(&doc)),
            ("DASHED2".to_string(), "WALLS".to_string()),
            "{version:?}"
        );
    }
}

/// Guard: a new document, and one whose names name nothing, have ByLayer and
/// Standard current.
#[test]
fn the_defaults_and_unknown_names_are_bylayer_and_standard() {
    for version in VERSIONS {
        let (mut doc, _, _) = document(version);
        let defaults = ("ByLayer".to_string(), "Standard".to_string());
        assert_eq!(current(&through_dwg(&doc)), defaults, "{version:?}");
        doc.header.current_linetype_name = "NOPE".to_string();
        doc.header.multiline_style = "NOPE".to_string();
        assert_eq!(
            current(&through_dwg(&doc)),
            defaults,
            "unknown, {version:?}"
        );
    }
}
