//! Counts a DXF file declares for the items that follow (HATCH boundary
//! vertices, seed points, spline data, pattern lines, ASSOCVARIABLE
//! dependencies) are a claim, not a promise. The reader keeps only the items
//! the file holds: a count larger than the data never turns into that many
//! default items.

use std::io::Cursor;

use acadrust::entities::hatch::{BoundaryEdge, Hatch};
use acadrust::entities::EntityType;
use acadrust::objects::{AssocVariable, AssociativeData, ObjectType};
use acadrust::{CadDocument, DxfReader};

/// Well past anything the files below hold, and small enough that a reader
/// which trusts it still finishes quickly.
const DECLARED: &str = "1000000";

fn dxf(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut text = String::new();
    for (code, value) in pairs {
        text.push_str(code);
        text.push('\n');
        text.push_str(value);
        text.push('\n');
    }
    text.into_bytes()
}

/// Recovers whatever a file holds, including one cut short mid-entity.
fn recover(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .recover()
        .unwrap()
        .document
}

/// A HATCH whose file ends right after `tail`.
fn truncated_hatch(tail: &[(&str, &str)]) -> Hatch {
    let mut pairs = vec![
        ("0", "SECTION"),
        ("2", "ENTITIES"),
        ("0", "HATCH"),
        ("5", "2A"),
        ("100", "AcDbEntity"),
        ("8", "0"),
        ("100", "AcDbHatch"),
        ("2", "SOLID"),
        ("70", "1"),
        ("71", "0"),
    ];
    pairs.extend_from_slice(tail);
    let document = recover(dxf(&pairs));
    let hatch = document.entities().find_map(|entity| match entity {
        EntityType::Hatch(hatch) => Some((**hatch).clone()),
        _ => None,
    });
    hatch.expect("the hatch is recovered")
}

fn edges(hatch: &Hatch) -> Vec<&BoundaryEdge> {
    hatch
        .paths
        .iter()
        .flat_map(|path| path.edges.iter())
        .collect()
}

#[test]
fn hatch_polyline_boundary_keeps_only_the_vertices_present() {
    let hatch = truncated_hatch(&[
        ("91", "1"),
        ("92", "2"),
        ("72", "0"),
        ("73", "1"),
        ("93", DECLARED),
        ("10", "1.0"),
        ("20", "2.0"),
    ]);
    let vertices: Vec<_> = edges(&hatch)
        .into_iter()
        .filter_map(|edge| match edge {
            BoundaryEdge::Polyline(polyline) => Some(polyline.vertices.len()),
            _ => None,
        })
        .collect();
    assert_eq!(vertices, vec![1]);
}

#[test]
fn hatch_seed_points_keep_only_the_points_present() {
    let hatch = truncated_hatch(&[("91", "0"), ("98", DECLARED), ("10", "3.0"), ("20", "4.0")]);
    assert_eq!(hatch.seed_points.len(), 1);
    assert_eq!(hatch.seed_points[0].x, 3.0);
    assert_eq!(hatch.seed_points[0].y, 4.0);
}

#[test]
fn hatch_spline_edge_keeps_only_the_control_points_present() {
    let hatch = truncated_hatch(&[
        ("91", "1"),
        ("92", "1"),
        ("93", "1"),
        ("72", "4"),
        ("94", "3"),
        ("73", "0"),
        ("74", "0"),
        ("95", "0"),
        ("96", DECLARED),
        ("10", "5.0"),
        ("20", "6.0"),
    ]);
    let control_points: Vec<_> = edges(&hatch)
        .into_iter()
        .filter_map(|edge| match edge {
            BoundaryEdge::Spline(spline) => Some(spline.control_points.len()),
            _ => None,
        })
        .collect();
    assert_eq!(control_points, vec![1]);
}

#[test]
fn hatch_spline_edge_keeps_only_the_fit_points_present() {
    let hatch = truncated_hatch(&[
        ("91", "1"),
        ("92", "1"),
        ("93", "1"),
        ("72", "4"),
        ("94", "3"),
        ("73", "0"),
        ("74", "0"),
        ("95", "0"),
        ("96", "0"),
        ("97", DECLARED),
        ("11", "7.0"),
        ("21", "8.0"),
    ]);
    let fit_points: Vec<_> = edges(&hatch)
        .into_iter()
        .filter_map(|edge| match edge {
            BoundaryEdge::Spline(spline) => Some(spline.fit_points.len()),
            _ => None,
        })
        .collect();
    assert_eq!(fit_points, vec![1]);
}

#[test]
fn hatch_pattern_keeps_only_the_lines_present() {
    // Group 78 is a 16-bit count, so the largest claim it can make is 32767.
    let hatch = truncated_hatch(&[("91", "0"), ("78", "32767"), ("53", "45.0"), ("79", "0")]);
    assert_eq!(hatch.pattern.lines.len(), 1);
}

#[test]
fn assoc_variable_keeps_only_the_dependencies_present() {
    let bytes = dxf(&[
        ("0", "SECTION"),
        ("2", "OBJECTS"),
        ("0", "ACDBASSOCVARIABLE"),
        ("5", "32"),
        ("330", "C"),
        ("100", "AcDbAssocAction"),
        ("90", "0"),
        ("90", "0"),
        ("330", "0"),
        ("360", "0"),
        ("90", "0"),
        ("90", "0"),
        ("90", "0"),
        ("100", "AcDbAssocVariable"),
        ("90", "0"),
        ("1", "d1"),
        ("1", ""),
        ("1", ""),
        ("1", ""),
        ("290", "0"),
        ("290", "0"),
        ("90", DECLARED),
        ("360", "77"),
        ("90", "0"),
        ("0", "ENDSEC"),
        ("0", "EOF"),
    ]);
    let document = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    let variable: Vec<&AssocVariable> = document
        .objects
        .values()
        .filter_map(|object| match object {
            ObjectType::Associative(associative) => match &associative.data {
                AssociativeData::Variable(variable) => Some(&**variable),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(variable.len(), 1);
    assert_eq!(variable[0].dependencies.len(), 1);
    assert_eq!(variable[0].dependencies[0].dependency.value(), 0x77);
}
