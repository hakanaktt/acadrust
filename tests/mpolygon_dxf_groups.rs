//! MPOLYGON's `AcDbMPolygon` groups, in the order the DXF reference lists
//! them: `70` the version (1), elevation `10/20/30`, extrusion `210/220/230`,
//! pattern name `2`, solid-fill flag `71`, loop count `91`, the loops (a
//! polyline loop as `92`, closed `73`, bulge `72`, `93` and its vertices),
//! pattern type `76` and pattern data, fill colour `63`, X direction
//! `11/21`, degenerate loop count `99`, then the gradient groups `450`-`470`
//! from AC1018. MPOLYGON has no hatch style (`75`) and no associativity.

use std::io::Cursor;

use acadrust::entities::{BoundaryEdge, BoundaryPath, BoundaryPathFlags, Hatch, PolylineEdge};
use acadrust::types::Vector2;
use acadrust::{CadDocument, Color, DxfReader, DxfVersion, DxfWriter, EntityType};

const FILL_COLOR: i16 = 5;

/// An MPOLYGON with one closed polyline loop, one vertex of it bulged.
fn mpolygon(solid: bool) -> Hatch {
    let mut hatch = Hatch::new();
    hatch.is_mpolygon = true;
    hatch.is_solid = solid;
    hatch.pattern.name = if solid { "SOLID" } else { "ANSI31" }.to_string();
    hatch.mpolygon_hatch_color = Color::from_index(FILL_COLOR);
    let mut polyline = PolylineEdge::new(Vec::new(), true);
    polyline.add_vertex(Vector2::new(0.0, 0.0), 0.0);
    polyline.add_vertex(Vector2::new(10.0, 0.0), 0.5);
    polyline.add_vertex(Vector2::new(10.0, 10.0), 0.0);
    polyline.add_vertex(Vector2::new(0.0, 10.0), 0.0);
    let flags = BoundaryPathFlags::from_bits(
        BoundaryPathFlags::EXTERNAL.bits() | BoundaryPathFlags::POLYLINE.bits(),
    );
    let mut path = BoundaryPath::with_flags(flags);
    path.add_edge(BoundaryEdge::Polyline(polyline));
    hatch.paths.push(path);
    hatch
}

fn document(version: DxfVersion, hatch: Hatch) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    doc.add_entity(EntityType::Hatch(Box::new(hatch))).unwrap();
    doc
}

fn write(doc: &CadDocument) -> String {
    String::from_utf8(DxfWriter::new(doc).write_to_vec().expect("DXF write")).expect("ASCII DXF")
}

fn read(dxf: &str) -> CadDocument {
    DxfReader::from_reader(Cursor::new(dxf.as_bytes().to_vec()))
        .expect("DXF open")
        .read()
        .expect("DXF read")
}

fn mpolygons(doc: &CadDocument) -> Vec<Hatch> {
    doc.entities()
        .filter_map(|entity| match entity {
            EntityType::Hatch(hatch) if hatch.is_mpolygon => Some(hatch.as_ref().clone()),
            _ => None,
        })
        .collect()
}

/// The groups of the first MPOLYGON after its `AcDbMPolygon` marker.
fn mpolygon_groups(dxf: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = dxf.lines().map(str::trim).collect();
    let pairs: Vec<(i32, String)> = lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0].parse().expect("group code"), pair[1].to_string()))
        .collect();
    let start = pairs
        .iter()
        .position(|(code, value)| *code == 0 && value == "MPOLYGON")
        .expect("an MPOLYGON");
    let marker = pairs[start..]
        .iter()
        .position(|(code, value)| *code == 100 && value == "AcDbMPolygon")
        .expect("the AcDbMPolygon marker")
        + start;
    pairs[marker + 1..]
        .iter()
        .take_while(|(code, _)| *code != 0)
        .cloned()
        .collect()
}

fn codes(groups: &[(i32, String)]) -> Vec<i32> {
    groups.iter().map(|(code, _)| *code).collect()
}

fn value(groups: &[(i32, String)], code: i32) -> Option<&str> {
    groups
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, value)| value.as_str())
}

#[test]
fn mpolygon_groups_follow_the_reference_order() {
    for solid in [true, false] {
        let groups = mpolygon_groups(&write(&document(DxfVersion::AC1032, mpolygon(solid))));
        let order = codes(&groups);
        let head = [70, 10, 20, 30, 210, 220, 230, 2, 71, 91, 92, 73, 72, 93];
        assert_eq!(order.get(..head.len()), Some(&head[..]), "{groups:?}");
        assert_eq!(value(&groups, 70), Some("1"), "the record's version");
        let fill = if solid { "1" } else { "0" };
        assert_eq!(value(&groups, 71), Some(fill), "the solid-fill flag");
        assert_eq!(value(&groups, 73), Some("1"), "the loop is closed");
        assert_eq!(value(&groups, 72), Some("1"), "the loop has a bulge");
        assert!(!order.contains(&75), "no hatch style: {groups:?}");
        assert!(!order.contains(&62), "the fill colour is 63: {groups:?}");
        assert!(!order.contains(&97), "no source objects: {groups:?}");
        let tail: Vec<i32> = order.iter().copied().skip_while(|c| *c != 63).collect();
        assert_eq!(
            tail.get(..5),
            Some(&[63, 11, 21, 99, 450][..]),
            "{groups:?}"
        );
        assert_eq!(value(&groups, 63), Some("5"), "the fill colour");
    }
}

#[test]
fn mpolygon_has_no_gradient_groups_before_ac1018() {
    let mut hatch = mpolygon(true);
    hatch.gradient_color.enabled = true;
    let groups = mpolygon_groups(&write(&document(DxfVersion::AC1015, hatch)));
    assert!(
        !codes(&groups).iter().any(|code| (450..=470).contains(code)),
        "{groups:?}"
    );
}

#[test]
fn mpolygon_reads_back_from_dxf() {
    for solid in [true, false] {
        let hatch = mpolygon(solid);
        let read = read(&write(&document(DxfVersion::AC1032, hatch.clone())));
        let back = mpolygons(&read);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].paths, hatch.paths, "solid {solid}");
        assert_eq!(back[0].is_solid, solid);
        assert_eq!(back[0].pattern.name, hatch.pattern.name);
        assert_eq!(back[0].mpolygon_hatch_color, hatch.mpolygon_hatch_color);
    }
}

/// A DXF with one pattern-filled MPOLYGON (a closed square, fill colour 5),
/// its `AcDbMPolygon` groups being `groups`.
fn mpolygon_dxf(groups: &str) -> String {
    format!(
        "0\nSECTION\n2\nENTITIES\n0\nMPOLYGON\n5\n2A\n100\nAcDbEntity\n8\n0\n\
         100\nAcDbMPolygon\n{groups}0\nENDSEC\n0\nEOF\n"
    )
}

const SQUARE: &str = "93\n4\n10\n0\n20\n0\n10\n10\n20\n0\n10\n10\n20\n10\n10\n0\n20\n10\n";

#[test]
fn mpolygon_in_the_reference_order_reads() {
    let groups = format!(
        "70\n1\n10\n0\n20\n0\n30\n0\n210\n0\n220\n0\n230\n1\n2\nANSI31\n71\n0\n\
         91\n1\n92\n3\n73\n1\n72\n0\n{SQUARE}76\n1\n52\n0\n41\n1\n77\n0\n78\n0\n\
         63\n5\n11\n1\n21\n0\n99\n0\n450\n0\n451\n0\n460\n0\n461\n0\n452\n0\n462\n1\n\
         453\n0\n470\n\n"
    );
    let back = mpolygons(&read(&mpolygon_dxf(&groups)));
    assert_eq!(back.len(), 1);
    assert!(!back[0].is_solid, "71 0: pattern filled");
    assert_eq!(back[0].pattern.name, "ANSI31");
    assert_eq!(back[0].mpolygon_hatch_color, Color::from_index(FILL_COLOR));
    assert_eq!(back[0].paths.len(), 1);
    let BoundaryEdge::Polyline(polyline) = &back[0].paths[0].edges[0] else {
        panic!("not a polyline loop: {:?}", back[0].paths[0]);
    };
    assert!(polyline.is_closed);
    assert_eq!(polyline.vertices.len(), 4);
}

#[test]
fn mpolygon_in_the_earlier_order_still_reads() {
    let groups = format!(
        "75\n0\n10\n0\n20\n0\n30\n0\n210\n0\n220\n0\n230\n1\n2\nANSI31\n70\n0\n71\n0\n\
         91\n1\n92\n3\n72\n0\n73\n1\n{SQUARE}97\n0\n75\n0\n76\n1\n52\n0\n41\n1\n77\n0\n78\n0\n\
         62\n5\n11\n1\n21\n0\n99\n0\n"
    );
    let back = mpolygons(&read(&mpolygon_dxf(&groups)));
    assert_eq!(back.len(), 1);
    assert!(!back[0].is_solid, "70 0: pattern filled");
    assert_eq!(back[0].mpolygon_hatch_color, Color::from_index(FILL_COLOR));
    assert_eq!(back[0].paths.len(), 1);
}
