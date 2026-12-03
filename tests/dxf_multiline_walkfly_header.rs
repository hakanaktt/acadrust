//! The DXF writer keeps $CMLJUST and $CMLSCALE (current multiline justification and scale) and,
//! from R2007 on, $STEPSPERSEC and $STEPSIZE (walk/fly settings). The DXF reader already reads all
//! four and AutoCAD writes them in the HEADER section (ACadSharp's `sample_AC1032_ascii.dxf`
//! writes $CMLJUST/$CMLSCALE after $CMLSTYLE and $STEPSPERSEC/$STEPSIZE before $3DDWFPREC), but
//! the writer left them out, so a DXF round trip reset them to their defaults.

use std::io::Cursor;

use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter};

fn round_trip(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().expect("write DXF");
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF")
}

fn document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::new();
    doc.version = version;
    let h = &mut doc.header;
    h.multiline_justification = 2;
    h.multiline_scale = 20.0;
    h.steps_per_second = 24.0;
    h.step_size = 100.0;
    doc
}

#[test]
fn multiline_justification_and_scale_survive_a_dxf_round_trip() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1032] {
        let back = round_trip(&document(version));
        assert_eq!(
            back.header.multiline_justification, 2,
            "$CMLJUST ({version:?})"
        );
        assert_eq!(back.header.multiline_scale, 20.0, "$CMLSCALE ({version:?})");
    }
}

#[test]
fn walk_and_fly_settings_survive_a_dxf_round_trip() {
    for version in [DxfVersion::AC1021, DxfVersion::AC1024, DxfVersion::AC1032] {
        let back = round_trip(&document(version));
        assert_eq!(
            back.header.steps_per_second, 24.0,
            "$STEPSPERSEC ({version:?})"
        );
        assert_eq!(back.header.step_size, 100.0, "$STEPSIZE ({version:?})");
    }
}
