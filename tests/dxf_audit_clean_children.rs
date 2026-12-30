//! What the reference application refuses or reports in a DXF of ours: MTEXT
//! background groups behind a bare window colour, polyline vertices that
//! differ from their polyline, and a `$HANDSEED` below a sort handle.

use acadrust::entities::{EntityType, Line, MText, PolygonMeshEntity, PolygonMeshVertex, Polyline3D};
use acadrust::objects::{ObjectType, SortEntitiesTable};
use acadrust::types::{Color, DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

/// The (code, value) pairs of `doc` as DXF.
fn pairs(doc: &CadDocument) -> Vec<(i32, String)> {
    let text = String::from_utf8(DxfWriter::new(doc).write_to_vec().unwrap()).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[code, value]| (code.parse().unwrap(), (*value).to_string()))
        .collect()
}

/// The groups of every record of type `name`.
fn records(pairs: &[(i32, String)], name: &str) -> Vec<Vec<(i32, String)>> {
    pairs
        .split(|(code, _)| *code == 0)
        .zip(std::iter::once("").chain(pairs.iter().filter(|p| p.0 == 0).map(|p| p.1.as_str())))
        .filter(|(_, kind)| *kind == name)
        .map(|(groups, _)| groups.to_vec())
        .collect()
}

fn value(groups: &[(i32, String)], code: i32) -> Option<&str> {
    groups.iter().find(|g| g.0 == code).map(|g| g.1.as_str())
}

#[test]
fn background_groups_follow_only_a_fill_or_a_frame() {
    let (new, old) = (DxfVersion::AC1032, DxfVersion::AC1027);
    for (flags, version, more) in [
        (0, new, false),
        (1, new, true),
        (2, new, false),
        (3, new, true),
        (16, new, true),
        (18, new, true),
        // Before 2018 a frame alone has no groups behind it.
        (1, old, true),
        (2, old, false),
        (16, old, false),
        (18, old, false),
        (19, old, true),
    ] {
        let mut doc = CadDocument::with_version(version);
        let mut note = MText::new();
        note.value = "NOTE".into();
        note.background_fill_flags = flags;
        note.background_color = Color::Index(1);
        doc.add_entity(EntityType::MText(Box::new(note))).unwrap();
        let pairs = pairs(&doc);
        let note = &records(&pairs, "MTEXT")[0];
        assert_eq!(value(note, 90).is_some(), flags != 0, "{flags}");
        assert_eq!(value(note, 45).is_some(), more, "{flags}");
        assert_eq!(value(note, 63).is_some(), more, "{flags}");
    }
}

#[test]
fn vertices_have_the_linetype_and_true_color_of_their_polyline() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let color = Color::Rgb { r: 10, g: 200, b: 30 };
    let mut path = Polyline3D::new();
    for x in 0..3 {
        path.add_vertex(Vector3::new(f64::from(x), 0.0, 1.0));
    }
    path.common.linetype = "Continuous".into();
    path.common.color = color;
    doc.add_entity(EntityType::Polyline3D(Box::new(path))).unwrap();
    let mut mesh = PolygonMeshEntity::new();
    (mesh.m_vertex_count, mesh.n_vertex_count) = (2, 2);
    mesh.vertices = (0..4).map(|_| PolygonMeshVertex::new()).collect();
    mesh.common.linetype = "Continuous".into();
    mesh.common.color = color;
    doc.add_entity(EntityType::PolygonMesh(mesh)).unwrap();

    let check = |doc: &CadDocument| {
        let pairs = pairs(doc);
        let vertices = records(&pairs, "VERTEX");
        assert_eq!(vertices.len(), 7);
        for vertex in &vertices {
            assert_eq!(value(vertex, 6), Some("Continuous"), "{vertex:?}");
            assert_eq!(value(vertex, 420), Some("706590"), "{vertex:?}");
            assert!(value(vertex, 62).is_some());
        }
    };
    check(&doc);
    // Read back from a DXF, they still do.
    let dxf = DxfWriter::new(&doc).write_to_vec().unwrap();
    let mut again = DxfReader::from_reader(std::io::Cursor::new(dxf)).unwrap().read().unwrap();
    check(&again);
    // An R12 file has no true colour, but the linetype.
    again.version = DxfVersion::AC1009;
    let pairs = pairs(&again);
    let vertices = records(&pairs, "VERTEX");
    assert_eq!(vertices.len(), 7);
    for vertex in &vertices {
        assert!(value(vertex, 6).is_some_and(|name| name.eq_ignore_ascii_case("Continuous")), "{vertex:?}");
    }
}

#[test]
fn the_handle_seed_lies_above_every_sort_handle() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let lines: Vec<_> = (0..4)
        .map(|y| {
            let at = |x| Vector3::new(x, f64::from(y), 0.0);
            doc.add_entity(EntityType::Line(Line::from_points(at(0.0), at(1.0)))).unwrap()
        })
        .collect();
    let model = doc.block_records.get("*Model_Space").unwrap().handle;
    let mut table = SortEntitiesTable::for_block(model);
    table.handle = doc.allocate_handle();
    table.owner_handle = doc.ensure_extension_dictionary(model);
    // Three of the four lines are listed.
    table.add_entry(lines[0], lines[1]);
    table.add_entry(lines[1], lines[0]);
    table.add_entry(lines[2], lines[2]);
    doc.objects.insert(table.handle, ObjectType::SortEntitiesTable(table));

    let pairs = pairs(&doc);
    let hex = |text: &str| u64::from_str_radix(text, 16).unwrap();
    let seed = pairs.iter().position(|p| p.1 == "$HANDSEED").unwrap() + 1;
    let seed = hex(&pairs[seed].1);
    let order = &records(&pairs, "SORTENTSTABLE")[0];
    let keys: Vec<u64> = order.iter().skip(1).filter(|g| g.0 == 5).map(|g| hex(&g.1)).collect();
    assert_eq!(keys.len(), 4);
    assert!(keys.iter().all(|key| *key < seed), "{keys:x?} below {seed:x}");
}
