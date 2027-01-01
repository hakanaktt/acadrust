use acadrust::entities::{Viewport, ViewportStatusFlags};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, EntityType};
use std::io::Cursor;

const ON: i32 = 0x8000;
const OFF: i32 = 0x20000;

fn drawing(bits: i32, off_screen: bool) -> CadDocument {
    let mut doc = CadDocument::new();
    let mut view = Viewport::new();
    view.id = 2;
    view.width = 160.;
    view.height = 100.;
    view.status = ViewportStatusFlags::from_bits(bits);
    view.off_screen = off_screen;
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(view)), "Layout1")
        .unwrap();
    doc
}

fn viewport(doc: &CadDocument) -> &Viewport {
    doc.entities()
        .find_map(|entity| match entity {
            EntityType::Viewport(view) if view.width == 160. => Some(view),
            _ => None,
        })
        .unwrap()
}

#[test]
fn explicit_off_bit_is_independent_of_legacy_on_and_clipping() {
    for bits in [0, ON, OFF, ON | OFF, ON | OFF | 0x10000 | 0x4000] {
        assert_eq!(ViewportStatusFlags::from_bits(bits).to_bits(), bits);
    }
}

#[test]
fn viewport_visibility_helpers_respect_explicit_off() {
    let mut view = Viewport::new();
    view.status = ViewportStatusFlags::from_bits(ON | OFF);
    assert!(!view.is_on());
    view.turn_on();
    assert!(view.is_on());
    assert_eq!(view.status.to_bits() & (ON | OFF), ON);
    view.turn_off();
    assert!(!view.is_on());
    assert_eq!(view.status.to_bits() & (ON | OFF), OFF);
}

#[test]
fn dxf_status_group_68_respects_explicit_off_and_off_screen() {
    for bits in [0, ON, OFF, ON | OFF] {
        for off_screen in [false, true] {
            let doc = drawing(bits, off_screen);
            let text = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
            let lines: Vec<_> = text.lines().collect();
            let fields: Vec<_> = lines.as_chunks::<2>().0.iter().collect();
            let start = fields
                .iter()
                .enumerate()
                .find_map(|(index, pair)| {
                    (pair[0].trim() == "0"
                        && pair[1].trim() == "VIEWPORT"
                        && fields[index + 1..]
                            .iter()
                            .take_while(|p| p[0].trim() != "0")
                            .any(|p| p[0].trim() == "40" && p[1].trim().parse::<f64>() == Ok(160.)))
                    .then_some(index)
                })
                .unwrap();
            let view_fields: Vec<_> = fields[start + 1..]
                .iter()
                .take_while(|p| p[0].trim() != "0")
                .collect();
            let group = |code: &str| -> i32 {
                view_fields.iter().find(|p| p[0].trim() == code).unwrap()[1]
                    .trim()
                    .parse()
                    .unwrap()
            };
            let expected = if bits & ON == 0 || bits & OFF != 0 {
                0
            } else if off_screen {
                -1
            } else {
                2
            };
            assert_eq!(
                group("68"),
                expected,
                "bits={bits:x}, off_screen={off_screen}"
            );
            assert_eq!(group("90") & (ON | OFF), bits & (ON | OFF));
        }
    }
}

#[test]
fn explicit_off_survives_dxf_and_dwg_readback() {
    for bits in [OFF, ON | OFF] {
        let doc = drawing(bits, false);
        let dxf = DxfReader::from_reader(Cursor::new(DxfWriter::new(&doc).write_to_vec().unwrap()))
            .unwrap()
            .read()
            .unwrap();
        let dwg = DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&doc).unwrap()))
            .read()
            .unwrap();
        for restored in [dxf, dwg] {
            let view = viewport(&restored);
            assert_eq!(view.status.to_bits() & (ON | OFF), bits);
            assert!(!view.is_on());
        }
    }
}

#[cfg(feature = "serde")]
#[test]
fn old_serialized_status_defaults_explicit_off_to_false() {
    let mut value = serde_json::to_value(ViewportStatusFlags::default_on()).unwrap();
    value.as_object_mut().unwrap().remove("is_off");
    let restored: ViewportStatusFlags = serde_json::from_value(value).unwrap();
    assert_eq!(restored.to_bits() & (ON | OFF), ON);
}

/// Group 68 is the viewport's display state, not its stored on/off: ZWCAD and AutoCAD write 0
/// there for the viewports of every layout that isn't current, with 0x8000 still set, and those
/// stay on. With group 90 present a viewport is off by 0x20000, or by 68 = 0 with 0x8000 clear.
#[test]
fn status_68_zero_is_off_only_without_the_on_bit() {
    for (bits, on) in [(ON, true), (ON | 0x4000, true), (0, false), (0x4000, false)] {
        let doc = drawing(bits, false);
        let text = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let mut out: Vec<String> = Vec::new();
        let mut in_view = false;
        for pair in lines.as_chunks::<2>().0 {
            let (code, value) = (pair[0].trim(), pair[1]);
            if code == "0" {
                in_view = value.trim() == "VIEWPORT";
            }
            let value = if in_view && code == "68" {
                "0".to_string()
            } else {
                value.to_string()
            };
            out.push(pair[0].to_string());
            out.push(value);
        }
        let dxf = DxfReader::from_reader(Cursor::new(out.join("\n").into_bytes()))
            .unwrap()
            .read()
            .unwrap();
        assert_eq!(viewport(&dxf).is_on(), on, "bits={bits:x}: DXF readback");
        let dwg = DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&dxf).unwrap()))
            .read()
            .unwrap();
        let view = viewport(&dwg);
        assert_eq!(
            view.status.to_bits() & OFF == 0,
            on,
            "bits={bits:x}: DWG off bit"
        );
        assert_eq!(view.is_on(), on, "bits={bits:x}: DWG readback");
    }
}

/// AutoCAD writes 68 = 0 and 69 = 0 for the viewports of a layout that was never displayed, and may
/// leave 0x8000 clear there. Only 0x20000 turns such a viewport off (#1985).
#[test]
fn a_viewport_of_a_layout_never_displayed_is_off_only_by_its_off_bit() {
    for (number, flags, on) in [
        (0, 0x8060, true),
        (0, 0x60, true),
        (0, 0x20060, false),
        (2, 0x60, false),
    ] {
        let what = format!("69 = {number}, 90 = {flags:x}");
        let dxf = format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
             0\nVIEWPORT\n5\n2A\n100\nAcDbEntity\n67\n1\n8\n0\n100\nAcDbViewport\n\
             10\n150\n20\n100\n30\n0\n40\n160\n41\n150\n68\n0\n69\n{number}\n12\n50\n22\n50\n\
             45\n120\n90\n{flags}\n0\nENDSEC\n0\nEOF\n"
        );
        let doc = DxfReader::from_reader(Cursor::new(dxf.into_bytes()))
            .unwrap()
            .read()
            .unwrap();
        assert_eq!(viewport(&doc).is_on(), on, "{what}: DXF");
        let dwg = DwgReader::from_stream(Cursor::new(DwgWriter::write_to_vec(&doc).unwrap()))
            .read()
            .unwrap();
        assert_eq!(viewport(&dwg).is_on(), on, "{what}: DWG");
        let again = DxfReader::from_reader(Cursor::new(DxfWriter::new(&doc).write_to_vec().unwrap()))
            .unwrap()
            .read()
            .unwrap();
        assert_eq!(viewport(&again).is_on(), on, "{what}: DXF again");
    }
}
