//! AutoCAD leaves out of a DXF the values of an underlay that are its defaults: the display flags (280) when they are
//! 11 (clipping, on, adjusted to the background), and the contrast (281) and fade (282) of a DWF or DGN underlay when
//! they are 75 and 25. Read by AutoCAD 2025 without the three groups, a DWF and a DGN underlay have 11, 75, 25 and a PDF
//! one 11, 100, 0.

use acadrust::entities::{EntityType, Underlay, UnderlayDisplayFlags, UnderlayType};
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

const AUTOCAD: UnderlayDisplayFlags = UnderlayDisplayFlags::CLIPPING
    .union(UnderlayDisplayFlags::ON)
    .union(UnderlayDisplayFlags::ADJUST_FOR_BACKGROUND);

/// An underlay in a DXF, with other values than the defaults, and its handle.
fn underlay_dxf(kind: UnderlayType) -> (String, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut underlay = Underlay::new(kind);
    underlay.flags = UnderlayDisplayFlags::ON | UnderlayDisplayFlags::MONOCHROME;
    (underlay.contrast, underlay.fade) = (60, 40);
    let handle = doc.add_entity(EntityType::Underlay(underlay)).unwrap();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    (String::from_utf8(bytes).unwrap(), handle)
}

/// The same without the groups of the underlay's own section.
fn without(text: &str, codes: &[&str]) -> Vec<u8> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::new();
    let mut inside = false;
    for pair in lines.chunks_exact(2) {
        let (code, value) = (pair[0].trim(), pair[1]);
        match code {
            "0" => inside = false,
            "100" => inside = value.trim() == "AcDbUnderlayReference",
            _ => {}
        }
        if !(inside && codes.contains(&code)) {
            out.push_str(&format!("{}\n{value}\n", pair[0]));
        }
    }
    out.into_bytes()
}

fn shown(doc: &CadDocument, handle: Handle) -> (UnderlayDisplayFlags, u8, u8) {
    match doc.get_entity(handle) {
        Some(EntityType::Underlay(u)) => (u.flags, u.contrast, u.fade),
        other => panic!("underlay lost, read {other:?}"),
    }
}

#[test]
fn a_dwf_or_dgn_underlay_without_its_values_has_autocads() {
    for kind in [UnderlayType::Dwf, UnderlayType::Dgn] {
        let (text, handle) = underlay_dxf(kind);
        let doc = read(without(&text, &["280", "281", "282"]));
        assert_eq!(shown(&doc, handle), (AUTOCAD, 75, 25), "{kind:?}");
    }
}

#[test]
fn a_pdf_underlay_without_its_values_has_autocads() {
    let (text, handle) = underlay_dxf(UnderlayType::Pdf);
    let doc = read(without(&text, &["280", "281", "282"]));
    assert_eq!(shown(&doc, handle), (AUTOCAD, 100, 0));
}

#[test]
fn values_that_are_given_are_kept() {
    let (text, handle) = underlay_dxf(UnderlayType::Dwf);
    let given = UnderlayDisplayFlags::ON | UnderlayDisplayFlags::MONOCHROME;
    assert_eq!(
        shown(&read(text.clone().into_bytes()), handle),
        (given, 60, 40)
    );
    let doc = read(without(&text, &["281"]));
    assert_eq!(shown(&doc, handle), (given, 75, 40));
}
