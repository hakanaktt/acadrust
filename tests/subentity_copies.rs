//! The records inside a compound entity: the extended data of mesh vertices and
//! faces in a save to the other text encoding, and a copy of the entity added
//! to its own drawing.

use acadrust::xdata::XDataValue;
use acadrust::{
    CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter, EntityType, Handle,
};
use std::collections::HashSet;
use std::io::Cursor;

const R2000: &[u8] = include_bytes!("fixtures/subentity-data/subentities-AC1015.dwg");
const R2018: &[u8] = include_bytes!("fixtures/subentity-data/subentities-AC1032.dwg");
const APP: &str = "SUBRECORD_TEST";
const POLYLINE_2D: u64 = 0x49;
const POLYLINE_3D: u64 = 0x56;
const INSERT: u64 = 0x63;
const MESH: u64 = 0x69;
const POLYFACE: u64 = 0x73;

fn read(bytes: &[u8]) -> CadDocument {
    DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
}

fn save(doc: &CadDocument) -> CadDocument {
    read(&DwgWriter::write_to_vec(doc).unwrap())
}

/// Handle, extended data, extension dictionary and reactors of each record inside `entity`.
type Part = (Handle, Option<String>, Option<Handle>, Vec<Handle>);

fn parts(entity: &EntityType) -> Vec<Part> {
    let text = |data: &acadrust::xdata::ExtendedData| {
        let record = data.get_record(APP)?;
        record.values.iter().find_map(|value| match value {
            // The AC1032 drawing has a zero at the end of each string.
            XDataValue::String(text) => Some(text.trim_end_matches('\0').to_string()),
            _ => None,
        })
    };
    let common = |c: &acadrust::entities::EntityCommon| {
        (c.handle, text(c.extended_data()), c.xdictionary_handle(), c.reactors().to_vec())
    };
    let compact = |handle, data: &Option<Box<acadrust::entities::SubentityData>>| {
        data.as_ref().map_or((handle, None, None, Vec::new()), |d| {
            (handle, text(&d.extended_data), d.xdictionary_handle, d.reactors.clone())
        })
    };
    let end = |handle: Option<Handle>, data| compact(handle.unwrap_or(Handle::NULL), data);
    match entity {
        EntityType::Polyline2D(p) => p
            .vertices
            .iter()
            .map(|v| compact(v.handle, &v.subentity))
            .chain([end(p.seqend_handle, &p.seqend_data)])
            .collect(),
        EntityType::Polyline3D(p) => p
            .vertices
            .iter()
            .map(|v| compact(v.handle, &v.subentity))
            .chain([end(p.seqend_handle, &p.seqend_data)])
            .collect(),
        EntityType::PolygonMesh(m) => m
            .vertices
            .iter()
            .map(|v| common(&v.common))
            .chain([end(m.seqend_handle, &m.seqend_data)])
            .collect(),
        EntityType::PolyfaceMesh(m) => m
            .vertices
            .iter()
            .map(|v| common(&v.common))
            .chain(m.faces.iter().map(|f| common(&f.common)))
            .chain([end(m.seqend_handle, &m.seqend_data)])
            .collect(),
        EntityType::Insert(i) => i
            .attributes
            .iter()
            .map(|a| common(&a.common))
            .chain([end(i.seqend_handle, &i.seqend_data)])
            .collect(),
        _ => panic!("not a compound entity"),
    }
}

fn parts_at(doc: &CadDocument, handle: Handle) -> Vec<Part> {
    parts(doc.get_entity(handle).unwrap_or_else(|| panic!("{handle} is missing")))
}

fn check_encoding(fixture: &[u8], target: DxfVersion) {
    let mut doc = read(fixture);
    doc.version = target;
    let saved = save(&doc);
    for (handle, expected) in [
        (MESH, &["corner of a polygon mesh"][..]),
        (POLYFACE, &["corner of a polyface mesh", "face of a polyface mesh"][..]),
    ] {
        let found: Vec<String> = parts_at(&saved, Handle::new(handle))
            .into_iter()
            .filter_map(|(_, text, ..)| text)
            .collect();
        for text in expected {
            assert!(
                found.iter().any(|t| t == text),
                "{target:?}, entity {handle:X}: {text:?} is not in {found:?}"
            );
        }
    }
}

#[test]
fn mesh_data_goes_from_code_page_to_unicode() {
    for target in [
        DxfVersion::AC1021,
        DxfVersion::AC1024,
        DxfVersion::AC1027,
        DxfVersion::AC1032,
    ] {
        check_encoding(R2000, target);
    }
}

#[test]
fn mesh_data_goes_from_unicode_to_code_page() {
    for target in [DxfVersion::AC1015, DxfVersion::AC1018] {
        check_encoding(R2018, target);
    }
}

#[test]
fn mesh_data_can_be_read_by_name() {
    for fixture in [R2000, R2018] {
        let doc = read(fixture);
        for (handle, text) in [
            (MESH, "corner of a polygon mesh"),
            (POLYFACE, "corner of a polyface mesh"),
            (POLYFACE, "face of a polyface mesh"),
        ] {
            let parts = parts_at(&doc, Handle::new(handle));
            assert!(parts.iter().any(|(_, t, ..)| t.as_deref() == Some(text)), "{text}");
        }
    }
}

/// A copy with no handle of its own, added beside its source.
fn with_copy(fixture: &[u8], source: u64) -> (CadDocument, Handle) {
    let mut doc = read(fixture);
    let mut copy = doc.get_entity(Handle::new(source)).unwrap().clone();
    copy.as_entity_mut().set_handle(Handle::NULL);
    let copy = doc.add_entity(copy).unwrap();
    (doc, copy)
}

fn check_copy(source: u64) {
    for fixture in [R2000, R2018] {
        let (doc, copy) = with_copy(fixture, source);
        let source = Handle::new(source);
        let before = parts_at(&doc, source);
        let saved = save(&doc);
        assert_eq!(parts_at(&saved, source), before, "the source stays as it was");

        let copied = parts_at(&saved, copy);
        let texts = |parts: &[Part]| parts.iter().map(|p| p.1.clone()).collect::<Vec<_>>();
        assert_eq!(texts(&copied), texts(&before), "the copy has every record");
        let taken: HashSet<Handle> = before.iter().map(|p| p.0).collect();
        for (handle, _, dictionary, reactors) in copied {
            assert!(!handle.is_null() && !taken.contains(&handle), "{handle} is the source's");
            assert_eq!(dictionary, None, "the dictionary belongs to the source");
            assert!(reactors.is_empty(), "the reactors belong to the source");
        }
    }
}

#[test]
fn a_copied_2d_polyline_keeps_its_vertices() {
    check_copy(POLYLINE_2D);
}

#[test]
fn a_copied_3d_polyline_keeps_its_vertices() {
    check_copy(POLYLINE_3D);
}

#[test]
fn a_copied_block_reference_keeps_its_attribute() {
    check_copy(INSERT);
}

#[test]
fn a_copied_polygon_mesh_keeps_its_vertices() {
    check_copy(MESH);
}

#[test]
fn a_copied_polyface_mesh_keeps_its_vertices_and_faces() {
    check_copy(POLYFACE);
}

#[test]
fn a_dxf_with_a_copy_names_every_record_once() {
    for source in [POLYLINE_2D, POLYLINE_3D, INSERT, MESH, POLYFACE] {
        let (doc, copy) = with_copy(R2018, source);
        let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let entities = lines.iter().position(|l| *l == "ENTITIES").unwrap();
        let mut seen = HashSet::new();
        for pair in lines[entities + 1..].chunks_exact(2) {
            if pair[0] == "0" && pair[1] == "ENDSEC" {
                break;
            }
            assert!(
                pair[0] != "5" || seen.insert(pair[1].to_string()),
                "copy of {source:X}: handle {} is there twice",
                pair[1]
            );
        }
        let saved = DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap();
        // A heavy 2D polyline can come back as a light one, which has no SEQEND.
        let count = |handle| match saved.get_entity(handle).unwrap() {
            EntityType::LwPolyline(p) => p.vertices.len() + 1,
            entity => parts(entity).len(),
        };
        assert!(count(copy) > 1, "copy of {source:X}");
        assert_eq!(count(copy), count(Handle::new(source)), "copy of {source:X}");
    }
}

/// Records a caller made with handles of its own, on an entity without one.
#[test]
fn free_handles_are_kept() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let handles: Vec<Handle> = (0..2).map(|_| doc.allocate_handle()).collect();
    let mut line = acadrust::entities::Polyline3D::new();
    for handle in &handles {
        let mut vertex = acadrust::entities::Vertex3DPolyline::new(acadrust::types::Vector3::ZERO);
        vertex.handle = *handle;
        line.vertices.push(vertex);
    }
    let line = doc.add_entity(EntityType::Polyline3D(Box::new(line))).unwrap();
    let saved: Vec<Handle> = parts_at(&save(&doc), line).iter().map(|p| p.0).collect();
    assert_eq!(saved[..2], handles[..]);
}

/// An R12 drawing has no objects: the reader adds the default ones, which must not take
/// the handle of an attribute the file holds.
#[test]
fn an_added_object_leaves_an_attribute_its_handle() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let taken = *doc.objects.keys().min_by_key(|h| h.value()).unwrap();
    let mut insert =
        acadrust::entities::Insert::new("*Model_Space", acadrust::types::Vector3::ZERO);
    let mut attribute = acadrust::entities::AttributeEntity::new("TAG".into(), "value".into());
    attribute.common.handle = taken;
    insert.attributes.push(attribute);
    let insert = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
    let count = doc.objects.len();
    doc.resolve_references();
    assert!(!doc.objects.contains_key(&taken), "the object gives way");
    assert_eq!(doc.objects.len(), count);
    assert_eq!(parts_at(&doc, insert)[0].0, taken);
}
