//! The DXF reader reads 42 more header variables than the DXF writer wrote, so
//! a DXF save put them back to their defaults: whether new dimensions are
//! associative ($DIMASSOC), what is drawn in draw order ($SORTENTS), how thick
//! lines end and join ($ENDCAPS, $JOINSTYLE), the sun's place ($LATITUDE,
//! $LONGITUDE, $TIMEZONE) and so on.
//!
//! The versions and group codes are those of the DXF files AutoCAD saved that
//! come with ACadSharp (`sample_AC1015_ascii.dxf` to `sample_AC1032_ascii.dxf`).

use std::io::Cursor;

use acadrust::document::HeaderVariables;
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DxfReader, DxfWriter};

/// A header where every variable here differs from its default.
fn changed() -> CadDocument {
    let mut doc = CadDocument::new();
    let h = &mut doc.header;
    // R2000.
    h.associate_dimensions = false;
    h.update_dimensions_while_dragging = false;
    h.user_timer = false;
    h.user_elapsed_time = 0.25;
    h.shade_edge = 1;
    h.shade_diffuse = 40;
    h.tree_depth = 3010;
    h.proxy_graphics = 0;
    h.ucs_ortho_view = 1;
    h.paper_ucs_ortho_view = 2;
    h.end_caps = 2;
    h.join_style = 1;
    h.viewport_scale_factor = 0.5;
    h.extended_names = false;
    h.ole_startup = true;
    h.xedit = false;
    h.stylesheet = "office.ctb".to_string();
    // R2004.
    h.dimension_associativity = 1;
    h.sort_entities = 96;
    h.index_control = 3;
    h.hide_text = 0;
    h.halo_gap = 5;
    h.obscured_color = 3;
    h.obscured_linetype = 2;
    h.intersection_color = 4;
    h.intersection_display = 1;
    h.project_name = "Tower".to_string();
    // R2007.
    h.loft_normals = 2;
    h.loft_param = 3;
    h.loft_angle1 = 1.0;
    h.loft_angle2 = 1.25;
    h.loft_magnitude1 = 2.0;
    h.loft_magnitude2 = 3.0;
    h.cast_shadow = 1;
    h.shadow_plane_location = 1.5;
    h.lens_length = 35.0;
    h.camera_height = 1.75;
    h.camera_display = true;
    h.latitude = 52.5;
    h.longitude = 13.25;
    h.north_direction = 0.5;
    h.timezone = 1000;
    doc
}

fn round_trip(doc: &CadDocument, version: DxfVersion, binary: bool) -> CadDocument {
    let mut doc = doc.clone();
    doc.version = version;
    let writer = if binary {
        DxfWriter::new_binary(&doc)
    } else {
        DxfWriter::new(&doc)
    };
    let bytes = writer.write_to_vec().expect("write DXF");
    DxfReader::from_reader(Cursor::new(bytes))
        .expect("open DXF")
        .read()
        .expect("read DXF")
}

macro_rules! assert_kept {
    ($read:expr, $set:expr, $what:expr, $($field:ident),* $(,)?) => {
        $(assert_eq!($read.$field, $set.$field, "{} in {}", stringify!($field), $what);)*
    };
}

fn assert_r2000(read: &HeaderVariables, set: &HeaderVariables, what: &str) {
    assert_kept!(
        read,
        set,
        what,
        associate_dimensions,
        update_dimensions_while_dragging,
        user_timer,
        user_elapsed_time,
        shade_edge,
        shade_diffuse,
        tree_depth,
        proxy_graphics,
        ucs_ortho_view,
        paper_ucs_ortho_view,
        end_caps,
        join_style,
        viewport_scale_factor,
        extended_names,
        ole_startup,
        xedit,
        stylesheet,
    );
}

fn assert_r2004(read: &HeaderVariables, set: &HeaderVariables, what: &str) {
    assert_kept!(
        read,
        set,
        what,
        dimension_associativity,
        sort_entities,
        index_control,
        hide_text,
        halo_gap,
        obscured_color,
        obscured_linetype,
        intersection_color,
        intersection_display,
        project_name,
    );
}

fn assert_r2007(read: &HeaderVariables, set: &HeaderVariables, what: &str) {
    assert_kept!(
        read,
        set,
        what,
        loft_normals,
        loft_param,
        loft_angle1,
        loft_angle2,
        loft_magnitude1,
        loft_magnitude2,
        cast_shadow,
        shadow_plane_location,
        lens_length,
        camera_height,
        camera_display,
        latitude,
        longitude,
        north_direction,
        timezone,
    );
}

const VERSIONS: [DxfVersion; 6] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

#[test]
fn settings_from_r2000_survive_a_dxf_round_trip() {
    let doc = changed();
    for version in VERSIONS {
        for binary in [false, true] {
            let read = round_trip(&doc, version, binary);
            assert_r2000(
                &read.header,
                &doc.header,
                &format!("{version:?} binary={binary}"),
            );
        }
    }
}

#[test]
fn settings_from_r2004_survive_a_dxf_round_trip() {
    let doc = changed();
    for version in &VERSIONS[1..] {
        for binary in [false, true] {
            let read = round_trip(&doc, *version, binary);
            assert_r2004(
                &read.header,
                &doc.header,
                &format!("{version:?} binary={binary}"),
            );
        }
    }
}

#[test]
fn settings_from_r2007_survive_a_dxf_round_trip() {
    let doc = changed();
    for version in &VERSIONS[2..] {
        for binary in [false, true] {
            let read = round_trip(&doc, *version, binary);
            assert_r2007(
                &read.header,
                &doc.header,
                &format!("{version:?} binary={binary}"),
            );
        }
    }
}

/// Guard: a version has only the variables AutoCAD writes to it.
#[test]
fn an_older_dxf_has_no_newer_settings() {
    let text = |version| {
        let mut doc = changed();
        doc.version = version;
        String::from_utf8(DxfWriter::new(&doc).write_to_vec().expect("write DXF")).expect("ASCII")
    };
    let r2000 = text(DxfVersion::AC1015);
    for name in [
        "$DIMASSOC",
        "$SORTENTS",
        "$PROJECTNAME",
        "$LATITUDE",
        "$TIMEZONE",
    ] {
        assert!(!r2000.contains(name), "{name} in AC1015");
    }
    let r2004 = text(DxfVersion::AC1018);
    for name in ["$LATITUDE", "$TIMEZONE", "$LENSLENGTH", "$CSHADOW"] {
        assert!(!r2004.contains(name), "{name} in AC1018");
    }
}
