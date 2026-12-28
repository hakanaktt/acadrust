//! The hook line of a LEADER: the short segment along the leader's
//! horizontal direction that ends at its last vertex.
//!
//! DWG stores the leader's vertices without the point the hook starts at,
//! and no flag for it; DXF writes that point as one more vertex when group
//! 75 is 1. The model keeps the vertices as DWG has them, so a drawing reads
//! the same from either format.

use std::io::Cursor;

use acadrust::entities::{EntityType, HooklineDirection, Leader, LeaderPathType};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

fn read_dxf(text: &str) -> CadDocument {
    DxfReader::from_reader(Cursor::new(text.as_bytes().to_vec()))
        .expect("open dxf")
        .read()
        .expect("read dxf")
}

fn dxf_text(doc: &CadDocument) -> String {
    String::from_utf8(DxfWriter::new(doc).write_to_vec().unwrap())
        .unwrap()
        .replace("\r\n", "\n")
}

/// A drawing whose `Standard` dimension style has arrows 2.5 long, with
/// `entities` (DXF text) in its ENTITIES section.
fn with_entities(entities: &str) -> CadDocument {
    let mut base = CadDocument::new();
    base.dim_styles.get_mut("Standard").unwrap().dimasz = 2.5;
    base.dim_styles.get_mut("Standard").unwrap().dimscale = 1.0;
    let text = dxf_text(&base);
    let (head, tail) = text.split_once("ENTITIES\n").expect("entities section");
    read_dxf(&format!("{head}ENTITIES\n{entities}{tail}"))
}

fn leader_of(document: &CadDocument) -> &Leader {
    document
        .entities()
        .find_map(|entity| match entity {
            EntityType::Leader(leader) => Some(leader),
            _ => None,
        })
        .expect("leader")
}

/// A text leader as AutoCAD writes it to DXF: up to (10, 40), down to
/// (30, 10), where a hook 2.5 long starts at (27.5, 10).
const HOOKED: &str = "\
  0\nLEADER\n  5\nFF\n100\nAcDbEntity\n  8\n0\n100\nAcDbLeader\n  3\nStandard\n\
 73\n0\n 74\n0\n 75\n1\n 40\n2.5\n 41\n8.0\n 76\n4\n\
 10\n0.0\n 20\n0.0\n 30\n0.0\n 10\n10.0\n 20\n40.0\n 30\n0.0\n\
 10\n27.5\n 20\n10.0\n 30\n0.0\n 10\n30.0\n 20\n10.0\n 30\n0.0\n";

fn points(leader: &Leader) -> Vec<(f64, f64)> {
    leader
        .vertices
        .iter()
        .map(|point| ((point.x * 1e6).round() / 1e6, (point.y * 1e6).round() / 1e6))
        .collect()
}

#[test]
fn dxf_hook_vertex_is_not_one_of_the_leader_vertices() {
    let document = with_entities(HOOKED);
    let leader = leader_of(&document);
    assert!(leader.hookline_enabled);
    assert_eq!(leader.hookline_direction, HooklineDirection::Opposite);
    assert_eq!(points(leader), [(0.0, 0.0), (10.0, 40.0), (30.0, 10.0)]);
    // The hook starts one arrow before the end, on the side the leader
    // comes from.
    let start = leader.hookline_start(2.5).expect("a hook");
    assert!((start.x - 27.5).abs() < 1e-9 && (start.y - 10.0).abs() < 1e-9);
}

#[test]
fn dxf_writes_the_hook_vertex_back() {
    let document = with_entities(HOOKED);
    let text = dxf_text(&document);
    let (_, rest) = text.split_once("\nLEADER").expect("the leader");
    let record = rest.split("\n  0\n").next().unwrap_or(rest);
    assert!(record.contains("\n 76\n     4\n"), "{record}");
    assert!(record.contains("\n 10\n27.5\n 20\n10.0\n"), "{record}");
    assert!(record.contains("\n 75\n     1\n"), "{record}");
    // And reads back as it was.
    let again = read_dxf(&text);
    assert_eq!(points(leader_of(&again)), points(leader_of(&document)));
    assert!(leader_of(&again).hookline_enabled);
}

#[test]
fn dwg_and_dxf_give_the_same_leader() {
    let document = with_entities(HOOKED);
    let from_dxf = leader_of(&document).clone();
    for version in [DxfVersion::AC1014, DxfVersion::AC1015, DxfVersion::AC1032] {
        let mut out = CadDocument::with_version(version);
        let mut leader = from_dxf.clone();
        leader.common.handle = acadrust::Handle::NULL;
        out.add_entity(EntityType::Leader(Box::new(leader))).unwrap();
        let bytes = DwgWriter::write_to_vec(&out).expect("write dwg");
        let read = DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .expect("read dwg");
        let from_dwg = leader_of(&read);
        assert_eq!(points(from_dwg), points(&from_dxf), "{version:?}");
        assert_eq!(
            from_dwg.hookline_enabled, from_dxf.hookline_enabled,
            "{version:?}: the hook"
        );
        assert_eq!(
            from_dwg.hookline_direction, from_dxf.hookline_direction,
            "{version:?}: the hook direction"
        );
    }
}

#[test]
fn r14_arrowhead_field_is_not_the_hook() {
    // AutoCAD saves 8 in that field for a spline leader, which has no hook,
    // and 0 for a hooked text leader. The field is kept as it is and the
    // hook follows from the geometry, as in later versions.
    let round_trip = |leader: Leader| {
        let mut out = CadDocument::with_version(DxfVersion::AC1014);
        out.add_entity(EntityType::Leader(Box::new(leader))).unwrap();
        let bytes = DwgWriter::write_to_vec(&out).expect("write dwg");
        let read = DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .expect("read dwg");
        leader_of(&read).clone()
    };
    let mut spline = Leader::from_vertices(vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 40.0, 0.0),
        Vector3::new(30.0, 40.0, 0.0),
    ]);
    spline.path_type = LeaderPathType::Spline;
    spline.arrowhead_type = 8;
    let read = round_trip(spline);
    assert_eq!(read.arrowhead_type, 8);
    assert!(!read.hookline_enabled);

    let hooked = Leader::from_vertices(vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 40.0, 0.0),
        Vector3::new(30.0, 10.0, 0.0),
    ]);
    let read = round_trip(hooked);
    assert_eq!(read.arrowhead_type, 0);
    assert!(read.hookline_enabled);
}

/// A leader of another writer: group 75 is 1 and the vertices are the
/// leader's own, whose last segment happens to run along the horizontal
/// direction for 12 units. That is no hook of an arrow's length (2.5), so
/// its start is a vertex like the others.
const HOOK_FLAG_ONLY: &str = "\
  0\nLEADER\n  5\nFF\n100\nAcDbEntity\n  8\n0\n100\nAcDbLeader\n  3\nStandard\n\
 73\n0\n 74\n0\n 75\n1\n 40\n2.5\n 41\n8.0\n 76\n3\n\
 10\n0.0\n 20\n0.0\n 30\n0.0\n 10\n10.0\n 20\n10.0\n 30\n0.0\n\
 10\n22.0\n 20\n10.0\n 30\n0.0\n";

#[test]
fn only_a_segment_of_the_arrow_size_is_taken_for_the_hook() {
    // AutoCAD's hook: one arrow long (DIMASZ times DIMSCALE), taken out.
    let hooked = with_entities(HOOKED);
    assert_eq!(points(leader_of(&hooked)), [(0.0, 0.0), (10.0, 40.0), (30.0, 10.0)]);
    // A horizontal last segment of another length is the leader's own.
    let flagged = with_entities(HOOK_FLAG_ONLY);
    let leader = leader_of(&flagged);
    assert!(leader.hookline_enabled);
    assert_eq!(points(leader), [(0.0, 0.0), (10.0, 10.0), (22.0, 10.0)]);
    // The size is the one in effect: the same file under a style whose
    // arrows are 12 long has a hook there.
    let overrides = "1001\nACAD\n1000\nDSTYLE\n1002\n{\n1070\n40\n1040\n4.8\n1002\n}\n";
    let scaled = with_entities(&format!("{HOOK_FLAG_ONLY}{overrides}"));
    assert_eq!(points(leader_of(&scaled)), [(0.0, 0.0), (22.0, 10.0)]);
}

#[test]
fn hook_starts_on_the_side_the_last_segment_comes_from() {
    let ending_at = |x: f64, y: f64| {
        let mut leader = Leader::from_vertices(vec![
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(10.0, 10.0, 0.0),
            Vector3::new(x, y, 0.0),
        ]);
        leader.hookline_enabled = true;
        leader
    };
    let start = |leader: &Leader| leader.hookline_start(2.0).map(|point| (point.x, point.y));
    // Heading along the horizontal direction, and against it.
    assert_eq!(start(&ending_at(30.0, 20.0)), Some((28.0, 20.0)));
    assert_eq!(start(&ending_at(-10.0, 20.0)), Some((-8.0, 20.0)));
    // Square to it, the flag decides.
    let mut square = ending_at(10.0, 30.0);
    square.hookline_direction = HooklineDirection::Opposite;
    assert_eq!(start(&square), Some((8.0, 30.0)));
    square.hookline_direction = HooklineDirection::Same;
    assert_eq!(start(&square), Some((12.0, 30.0)));
    // No hook: the flag is off, a spline, a size that is not positive.
    let mut plain = ending_at(30.0, 20.0);
    assert_eq!(plain.hookline_start(0.0), None);
    plain.hookline_enabled = false;
    assert_eq!(plain.hookline_start(2.0), None);
    let mut spline = ending_at(30.0, 20.0);
    spline.path_type = LeaderPathType::Spline;
    assert_eq!(spline.hookline_start(2.0), None);
}

#[test]
fn exploded_leader_keeps_its_hook() {
    // The exploded line runs to where the hook starts, one arrow of the
    // dimension style before the last vertex, as it did when that point was
    // a vertex.
    let mut document = with_entities(HOOKED);
    let leader = EntityType::Leader(Box::new(leader_of(&document).clone()));
    let parts = document.explode_entity(&leader);
    let line = parts
        .iter()
        .find_map(|part| match part {
            EntityType::LwPolyline(line) => Some(line),
            _ => None,
        })
        .expect("the leader line");
    let end: Vec<(f64, f64)> = line.vertices[line.vertices.len() - 2..]
        .iter()
        .map(|vertex| (vertex.location.x, vertex.location.y))
        .collect();
    assert_eq!(end, [(27.5, 10.0), (30.0, 10.0)]);
}
