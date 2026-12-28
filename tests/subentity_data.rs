// A small program created both DWGs from scratch with ACadSharp 3.8.67 for
// these tests. They contain two 2D polylines (49, 52), a 3D polyline (56),
// a block reference with one attribute (63), a polygon mesh (69), and a
// polyface mesh (73). Handles here are hexadecimal in both drawings.
//
// These records carry extended data, reactor 48, and an extension dictionary.
// Each row gives the record handle, dictionary handle, string, and number:
// 4A  50  "end of a 2D polyline"                   7
// 4C  4E  "corner of a 2D polyline"                7
// 57  5D  "end of a 3D polyline"                   7
// 59  5B  "corner of a 3D polyline"                7
// 64  67  "end of a block reference's attributes"  7
// 6A  71  "end of a polygon mesh"                  7
// 6C  6F  "corner of a polygon mesh"               7
// 74  7D  "end of a polyface mesh"                 7
// 76  79  "corner of a polyface mesh"              7
// 78  7B  "face of a polyface mesh"                7
//
// These records carry extended data alone:
// 4D      "corner of a 2D polyline, data only"     9
// 53      "end of a 2D polyline, data only"        9
// 5A      "corner of a 3D polyline, data only"     9
//
// The application is SUBRECORD_TEST (47). Each extension dictionary has one
// SUBRECORD_ENTRY. The strings are stored as two-byte units with a closing
// zero in AC1032, and as bytes with code page 30 and no closing zero in AC1015.
// Each string is followed by its 16-bit number.
//
// Autodesk's DXF Reference lists VERTEX and SEQEND in "About the DXF ENTITIES
// Section". "SEQEND (DXF)" refers to "Common Group Codes for Entities (DXF)",
// which lists optional reactors and extension dictionaries. "About Extended
// Data (DXF)" describes extended data following an entity's normal definition.
// Corners and end markers can therefore carry all three as entities.

use acadrust::entities::{PolyfaceMesh, Polyline2D, Polyline3D};
use acadrust::io::dwg::dwg_stream_readers::{
    handle_reader::read_handles,
    object_reader::{
        common::{
            OBJ_INSERT, OBJ_POLYLINE_2D, OBJ_POLYLINE_3D, OBJ_POLYLINE_MESH, OBJ_POLYLINE_PFACE,
            OBJ_SEQEND, OBJ_VERTEX_2D, OBJ_VERTEX_3D, OBJ_VERTEX_MESH, OBJ_VERTEX_PFACE,
            OBJ_VERTEX_PFACE_FACE,
        },
        DwgObjectReader,
    },
};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType, Handle};
use std::{collections::BTreeMap, io::Cursor};

#[derive(Debug, PartialEq, Eq)]
struct AttachedData {
    eed_raw: Vec<(u64, Vec<u8>)>,
    reactors: Vec<u64>,
    xdictionary_handle: Option<u64>,
}

struct Subentity {
    kind: i16,
    owner: u64,
    data: AttachedData,
}

#[derive(Default)]
struct Records {
    kinds: BTreeMap<u64, i16>,
    subentities: BTreeMap<u64, Subentity>,
}

type Identity = (i16, u64, Option<i16>);

impl Records {
    fn identity(&self, record: &Subentity) -> Identity {
        (record.kind, record.owner, self.kinds.get(&record.owner).copied())
    }

    fn identity_at(&self, handle: u64) -> Option<Identity> {
        self.subentities.get(&handle).map(|record| self.identity(record))
    }

    fn snapshot(&self, handle: u64) -> Option<(Identity, &AttachedData)> {
        self.subentities
            .get(&handle)
            .map(|record| (self.identity(record), &record.data))
    }
}

fn scan(bytes: &[u8]) -> Records {
    let mut reader = DwgReader::from_stream(Cursor::new(bytes));
    let header = reader.read_file_header().unwrap();
    let version = DxfVersion::from_version_string(&header.version_string);
    let mut handles =
        read_handles(&reader.get_section_buffer("AcDb:Handles", &header).unwrap()).unwrap();
    handles
        .values_mut()
        .for_each(|offset| *offset -= header.objects_base_offset);
    let raw = DwgObjectReader::new(
        reader.get_section_buffer("AcDb:AcDbObjects", &header).unwrap(),
        version,
        handles,
    )
    .unwrap();

    let mut records = Records::default();
    for handle in raw.handles() {
        let offset = raw.offset_for(handle).unwrap();
        let (kind, mut bits) = raw
            .read_record_at(offset as usize)
            .unwrap_or_else(|err| panic!("cannot read record {handle:X}: {err}"));
        records.kinds.insert(handle, kind);
        if matches!(
            kind,
            OBJ_SEQEND
                | OBJ_VERTEX_2D
                | OBJ_VERTEX_3D
                | OBJ_VERTEX_MESH
                | OBJ_VERTEX_PFACE
                | OBJ_VERTEX_PFACE_FACE
        ) {
            let entity = raw.read_common_entity_data(&mut bits, kind);
            assert_eq!(entity.common.handle, handle, "record at handle {handle:X}");
            records.subentities.insert(
                handle,
                Subentity {
                    kind,
                    owner: entity.owner_handle,
                    data: AttachedData {
                        eed_raw: entity.common.eed_raw,
                        reactors: entity.reactors,
                        xdictionary_handle: entity.xdictionary_handle,
                    },
                },
            );
        }
    }
    records
}

fn rewrite(bytes: &[u8]) -> Vec<u8> {
    let doc = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    DwgWriter::write_to_vec(&doc).unwrap()
}

struct MarkedRecord {
    handle: u64,
    kind: i16,
    owner: u64,
    owner_kind: i16,
    xdictionary: Option<u64>,
}

impl MarkedRecord {
    fn check_identity(&self, actual: Option<Identity>) {
        assert_eq!(
            actual,
            Some((self.kind, self.owner, Some(self.owner_kind))),
            "subentity {:X}: expected fixture identity (kind, owner, owner's kind)",
            self.handle
        );
    }
}

macro_rules! marked_records {
    ($($name:ident: $handle:literal, $kind:ident, $owner:literal, $owner_kind:ident, $xdict:expr;)*) => {
        $(const $name: MarkedRecord = MarkedRecord {
            handle: $handle,
            kind: $kind,
            owner: $owner,
            owner_kind: $owner_kind,
            xdictionary: $xdict,
        };)*
        const MARKED_RECORDS: &[MarkedRecord] = &[$($name),*];
    };
}

marked_records! {
    END_2D:           0x4A, OBJ_SEQEND,            0x49, OBJ_POLYLINE_2D,    Some(0x50);
    CORNER_2D:        0x4C, OBJ_VERTEX_2D,         0x49, OBJ_POLYLINE_2D,    Some(0x4E);
    CORNER_2D_DATA:   0x4D, OBJ_VERTEX_2D,         0x49, OBJ_POLYLINE_2D,    None;
    END_2D_DATA:      0x53, OBJ_SEQEND,            0x52, OBJ_POLYLINE_2D,    None;
    END_3D:           0x57, OBJ_SEQEND,            0x56, OBJ_POLYLINE_3D,    Some(0x5D);
    CORNER_3D:        0x59, OBJ_VERTEX_3D,         0x56, OBJ_POLYLINE_3D,    Some(0x5B);
    CORNER_3D_DATA:   0x5A, OBJ_VERTEX_3D,         0x56, OBJ_POLYLINE_3D,    None;
    END_INSERT:       0x64, OBJ_SEQEND,            0x63, OBJ_INSERT,         Some(0x67);
    END_MESH:         0x6A, OBJ_SEQEND,            0x69, OBJ_POLYLINE_MESH,  Some(0x71);
    CORNER_MESH:      0x6C, OBJ_VERTEX_MESH,       0x69, OBJ_POLYLINE_MESH,  Some(0x6F);
    END_POLYFACE:     0x74, OBJ_SEQEND,            0x73, OBJ_POLYLINE_PFACE, Some(0x7D);
    CORNER_POLYFACE:  0x76, OBJ_VERTEX_PFACE,      0x73, OBJ_POLYLINE_PFACE, Some(0x79);
    FACE_POLYFACE:    0x78, OBJ_VERTEX_PFACE_FACE, 0x73, OBJ_POLYLINE_PFACE, Some(0x7B);
}

fn check_fixture_marks(original: &Records, written: &Records) {
    for record in MARKED_RECORDS {
        let handle = record.handle;
        let before = original.snapshot(handle);
        record.check_identity(before.map(|(identity, _)| identity));
        let (identity, data) = before.unwrap();
        check_identity_preserved(handle, Some(identity), written.identity_at(handle));
        assert!(
            matches!(data.eed_raw.as_slice(), [(0x47, bytes)] if !bytes.is_empty()),
            "subentity {handle:X} should carry extended data for application 47: {:X?}",
            data.eed_raw
        );
        let reactors: &[u64] = if record.xdictionary.is_some() { &[0x48] } else { &[] };
        assert_eq!(data.reactors, reactors, "reactors of subentity {handle:X}");
        assert_eq!(
            data.xdictionary_handle, record.xdictionary,
            "extension dictionary of subentity {handle:X}"
        );
    }
}

fn check_identity_preserved(handle: u64, before: Option<Identity>, after: Option<Identity>) {
    assert_eq!(
        after, before,
        "subentity {handle:X}: identity (kind, owner, owner's kind), \
         written on the left and original on the right"
    );
}

fn check_record_identities(original: &Records, written: &Records) {
    for (&handle, record) in &original.subentities {
        check_identity_preserved(
            handle,
            Some(original.identity(record)),
            written.identity_at(handle),
        );
    }
    for (&handle, record) in &written.subentities {
        if !original.subentities.contains_key(&handle) {
            check_identity_preserved(handle, None, Some(written.identity(record)));
        }
    }
    for record in MARKED_RECORDS {
        record.check_identity(original.identity_at(record.handle));
    }
}

fn check_attachment(record: &MarkedRecord, original: &Records, written: &Records) {
    let before = original.snapshot(record.handle);
    let after = written.snapshot(record.handle);
    assert_eq!(
        after, before,
        "subentity {0:X}: written record {0:X} must match original record {0:X} \
         (written on the left, original on the right)",
        record.handle
    );
    record.check_identity(before.map(|(identity, _)| identity));
}

fn check_empty_owner_marker(
    version: DxfVersion,
    build_owner: impl FnOnce(Handle) -> EntityType,
) {
    let mut doc = CadDocument::with_version(version);
    let marker = doc.allocate_handle();
    let owner = doc.add_entity(build_owner(marker)).unwrap().value();
    let first = DwgWriter::write_to_vec(&doc).unwrap();
    let second = rewrite(&first);
    let ends = |records: Records| {
        records
            .subentities
            .into_iter()
            .filter(|(_, record)| record.kind == OBJ_SEQEND && record.owner == owner)
            .map(|(handle, _)| handle)
            .collect::<Vec<_>>()
    };
    let before = ends(scan(&first));
    let after = ends(scan(&second));
    assert_eq!(before, [marker.value()], "first SEQEND for owner {owner:X}");
    assert_eq!(
        after, before,
        "SEQEND for owner {owner:X}: second write {after:X?}, first write {before:X?}"
    );
}

macro_rules! version_tests {
    ($module:ident, $version:ident, $fixture:literal) => {
        mod $module {
            use super::*;

            const FIXTURE: &[u8] = include_bytes!($fixture);

            fn round_trip() -> (Records, Records) {
                (scan(FIXTURE), scan(&rewrite(FIXTURE)))
            }

            #[test]
            fn fixture_has_marked_subentities() {
                let (original, written) = round_trip();
                check_fixture_marks(&original, &written);
            }

            #[test]
            fn keeps_subentity_identities() {
                let (original, written) = round_trip();
                check_record_identities(&original, &written);
            }

            #[test]
            fn keeps_mesh_corner_and_face_attachments() {
                let (original, written) = round_trip();
                for record in [&CORNER_MESH, &CORNER_POLYFACE, &FACE_POLYFACE] {
                    check_attachment(record, &original, &written);
                }
            }

            attachment_test!(keeps_2d_corner_attachments, CORNER_2D);
            attachment_test!(keeps_2d_corner_data_only, CORNER_2D_DATA);
            attachment_test!(keeps_3d_corner_attachments, CORNER_3D);
            attachment_test!(keeps_3d_corner_data_only, CORNER_3D_DATA);
            attachment_test!(keeps_2d_end_attachments, END_2D);
            attachment_test!(keeps_3d_end_attachments, END_3D);
            attachment_test!(keeps_mesh_end_attachments, END_MESH);
            attachment_test!(keeps_polyface_end_attachments, END_POLYFACE);
            attachment_test!(keeps_insert_end_attachments, END_INSERT);
            attachment_test!(keeps_end_data_only, END_2D_DATA);

            #[test]
            fn keeps_empty_2d_end_handle() {
                check_empty_owner_marker(DxfVersion::$version, |marker| {
                    let mut owner = Polyline2D::new();
                    owner.seqend_handle = Some(marker);
                    EntityType::Polyline2D(Box::new(owner))
                });
            }

            #[test]
            fn keeps_empty_3d_end_handle() {
                check_empty_owner_marker(DxfVersion::$version, |marker| {
                    let mut owner = Polyline3D::new();
                    owner.seqend_handle = Some(marker);
                    EntityType::Polyline3D(Box::new(owner))
                });
            }

            #[test]
            fn keeps_empty_polyface_end_handle() {
                check_empty_owner_marker(DxfVersion::$version, |marker| {
                    let mut owner = PolyfaceMesh::new();
                    owner.seqend_handle = Some(marker);
                    EntityType::PolyfaceMesh(Box::new(owner))
                });
            }
        }
    };
}

macro_rules! attachment_test {
    ($test:ident, $record:ident) => {
        #[test]
        fn $test() {
            let (original, written) = round_trip();
            check_attachment(&$record, &original, &written);
        }
    };
}

version_tests!(r2000, AC1015, "fixtures/subentity-data/subentities-AC1015.dwg");
version_tests!(r2018, AC1032, "fixtures/subentity-data/subentities-AC1032.dwg");

#[cfg(feature = "serde")]
#[test]
fn reads_polyline_and_vertex_json_without_subentity_fields() {
    use acadrust::{entities::Vertex2D, types::Vector3};

    let mut polyline = Polyline2D::new();
    polyline.add_vertex(Vertex2D::new(Vector3::new(1.0, 2.0, 3.0)));
    let mut json = serde_json::to_value(&polyline).unwrap();
    json.as_object_mut().unwrap().remove("seqend_data");
    json["vertices"][0]
        .as_object_mut()
        .unwrap()
        .remove("subentity");

    let read: Polyline2D = serde_json::from_value(json).unwrap();
    assert!(read.seqend_data.is_none());
    assert!(read.vertices[0].subentity.is_none());
}

mod editing {
    use super::*;
    use acadrust::{
        entities::{Line, Vertex2D, Vertex3DPolyline},
        io::dwg::{dwg_stream_readers::bit_reader::DwgBitReader, DwgVersion},
        types::Vector3,
    };
    use std::collections::BTreeSet;

    const R2000: &[u8] = include_bytes!("fixtures/subentity-data/subentities-AC1015.dwg");
    const R2018: &[u8] = include_bytes!("fixtures/subentity-data/subentities-AC1032.dwg");

    fn read(bytes: &[u8]) -> CadDocument {
        DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
    }

    fn assert_unique_handles(bytes: &[u8], records: &Records) {
        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let header = reader.read_file_header().unwrap();
        let handles = reader.get_section_buffer("AcDb:Handles", &header).unwrap();
        let version = DxfVersion::from_version_string(&header.version_string);
        let mut bits = DwgBitReader::new(
            handles,
            DwgVersion::from_dxf_version(version).unwrap(),
            version,
        );
        // Inspect the actual handle pairs: collecting them into a map would
        // silently overwrite a duplicate.
        let mut seen = BTreeSet::new();
        loop {
            let start = bits.position();
            let size = u16::from_be_bytes([bits.read_byte(), bits.read_byte()]);
            if size == 2 {
                break;
            }
            assert!((3..=2048).contains(&size), "invalid handle chunk at {start}");
            let end = start + usize::from(size);
            let mut handle = 0;
            while bits.position() < end {
                handle += bits.read_modular_char();
                assert!(seen.insert(handle), "duplicate handle {handle:X}");
                bits.read_signed_modular_char();
            }
            assert_eq!(bits.position(), end, "handle pair crosses chunk boundary");
            bits.advance(2); // CRC
        }
        assert_eq!(seen.len(), records.kinds.len());
    }

    #[derive(Clone, Copy)]
    enum VertexEdit {
        Delete,
        Insert,
    }

    fn edit_vertices<V>(
        vertices: &mut Vec<V>,
        handle: impl Fn(&V) -> Handle,
        new_vertex: impl FnOnce(Vector3) -> V,
        edit: VertexEdit,
        first: u64,
        second: u64,
    ) {
        let find = |wanted| {
            vertices
                .iter()
                .position(|v| handle(v).value() == wanted)
                .unwrap_or_else(|| panic!("fixture is missing vertex {wanted:X}"))
        };
        let first_index = find(first);
        match edit {
            VertexEdit::Delete => {
                vertices.remove(first_index);
            }
            VertexEdit::Insert => {
                let second_index = find(second);
                assert_eq!(first_index.abs_diff(second_index), 1, "fixture vertex order");
                vertices.insert(
                    first_index.max(second_index),
                    new_vertex(Vector3::new(12.0, 34.0, 0.0)),
                );
            }
        }
    }

    fn check_vertex_edit(edit: VertexEdit) {
        for fixture in [R2000, R2018] {
            let original = scan(fixture);
            for (first, second, end) in [
                (&CORNER_2D, &CORNER_2D_DATA, &END_2D),
                (&CORNER_3D, &CORNER_3D_DATA, &END_3D),
            ] {
                let mut doc = read(fixture);
                let owner = Handle::from(first.owner);
                let entity = doc.get_entity_mut(owner).unwrap();
                match entity {
                    EntityType::Polyline2D(p) => edit_vertices(
                        &mut p.vertices,
                        |v| v.handle,
                        Vertex2D::new,
                        edit,
                        first.handle,
                        second.handle,
                    ),
                    EntityType::Polyline3D(p) => edit_vertices(
                        &mut p.vertices,
                        |v| v.handle,
                        Vertex3DPolyline::new,
                        edit,
                        first.handle,
                        second.handle,
                    ),
                    _ => panic!("fixture owner {owner} is not a polyline"),
                }

                let bytes = DwgWriter::write_to_vec(&doc).unwrap();
                let written = scan(&bytes);
                assert_unique_handles(&bytes, &written);
                for (&handle, record) in &original.subentities {
                    if record.owner != first.owner {
                        continue;
                    }
                    if matches!(edit, VertexEdit::Delete) && handle == first.handle {
                        assert!(!written.kinds.contains_key(&handle), "deleted vertex {handle:X}");
                    } else {
                        assert_eq!(
                            written.snapshot(handle), original.snapshot(handle),
                            "attachments of surviving subentity {handle:X}",
                        );
                    }
                }
                check_attachment(end, &original, &written);

                let mut added = written.subentities.iter().filter(|&(handle, record)| {
                    record.owner == first.owner && !original.subentities.contains_key(handle)
                });
                if matches!(edit, VertexEdit::Insert) {
                    let (&handle, record) = added.next().expect("inserted vertex must be written");
                    assert!(
                        !original.kinds.contains_key(&handle),
                        "inserted handle was already used"
                    );
                    assert_eq!(
                        written.identity(record),
                        (first.kind, first.owner, Some(first.owner_kind))
                    );
                    assert_eq!(
                        record.data,
                        AttachedData {
                            eed_raw: Vec::new(),
                            reactors: Vec::new(),
                            xdictionary_handle: None,
                        },
                        "new vertex inherited attachments"
                    );
                    let back = read(&bytes);
                    let handles: Vec<_> = match back.get_entity(owner).unwrap() {
                        EntityType::Polyline2D(p) => {
                            p.vertices.iter().map(|v| v.handle.value()).collect()
                        }
                        EntityType::Polyline3D(p) => {
                            p.vertices.iter().map(|v| v.handle.value()).collect()
                        }
                        _ => panic!("written owner {owner} is not a polyline"),
                    };
                    assert!(
                        handles.windows(3).any(|w| {
                            w == [first.handle, handle, second.handle]
                                || w == [second.handle, handle, first.handle]
                        }),
                        "new vertex is not between the marked vertices: {handles:X?}"
                    );
                }
                assert!(added.next().is_none(), "unexpected extra record for {owner}");
            }
        }
    }

    #[test]
    fn deleting_a_vertex_preserves_the_surviving_attachments() {
        check_vertex_edit(VertexEdit::Delete);
    }

    #[test]
    fn inserting_a_vertex_does_not_move_attachments() {
        check_vertex_edit(VertexEdit::Insert);
    }

    fn check_erased_targets(fixture: &[u8]) {
        const REACTOR: u64 = 0x48;
        let original = scan(fixture);
        // Erase each kind separately, then both, while a second reactor
        // on each record keeps its target in every case.
        for (erase_reactor, erase_dictionary) in [(true, false), (false, true), (true, true)] {
            let mut doc = read(fixture);
            let live_reactor = doc
                .add_entity(EntityType::Line(Line::from_points(
                    Vector3::ZERO,
                    Vector3::new(1.0, 0.0, 0.0),
                )))
                .unwrap();
            let Some(EntityType::Polyline2D(polyline)) =
                doc.get_entity_mut(Handle::from(CORNER_2D.owner))
            else {
                panic!("fixture is missing the 2D polyline");
            };
            let vertex = polyline
                .vertices
                .iter_mut()
                .find(|vertex| vertex.handle.value() == CORNER_2D.handle)
                .unwrap();
            for data in [
                vertex.subentity.as_deref_mut().unwrap(),
                polyline.seqend_data.as_deref_mut().unwrap(),
            ] {
                assert_eq!(data.reactors, [Handle::from(REACTOR)]);
                data.reactors.push(live_reactor);
            }
            if erase_reactor {
                assert!(doc.objects.remove(&Handle::from(REACTOR)).is_some());
            }
            if erase_dictionary {
                for record in [&CORNER_2D, &END_2D] {
                    let dictionary = Handle::from(record.xdictionary.unwrap());
                    assert!(doc.objects.remove(&dictionary).is_some());
                }
            }

            let written = scan(&DwgWriter::write_to_vec(&doc).unwrap());
            assert_eq!(written.kinds.contains_key(&REACTOR), !erase_reactor);
            let live = live_reactor.value();
            assert!(
                written.kinds.contains_key(&live),
                "live reactor target {live:X}"
            );
            let remaining_reactors = [&CORNER_2D, &END_2D].map(|record| {
                let (identity, before) = original.snapshot(record.handle).unwrap();
                let (after_identity, after) = written.snapshot(record.handle).unwrap();
                let handle = record.handle;
                let dictionary = record.xdictionary.unwrap();
                assert_eq!(after_identity, identity, "record {handle:X}");
                assert!(!before.eed_raw.is_empty());
                assert_eq!(after.eed_raw, before.eed_raw, "extended data of {handle:X}");

                assert_eq!(before.reactors, [REACTOR], "fixture reactors of {handle:X}");
                assert_eq!(before.xdictionary_handle, Some(dictionary));
                let kept_dictionary = (!erase_dictionary).then_some(dictionary);
                assert_eq!(written.kinds.contains_key(&dictionary), !erase_dictionary);
                assert_eq!(
                    after.xdictionary_handle, kept_dictionary,
                    "dictionary of {handle:X}"
                );
                after.reactors.as_slice()
            });
            let expected: &[u64] = if erase_reactor {
                &[live]
            } else {
                &[REACTOR, live]
            };
            assert_eq!(
                remaining_reactors, [expected; 2],
                "reactors of VERTEX and SEQEND"
            );
        }
    }

    #[test]
    fn erased_targets_are_filtered_in_r2000() {
        check_erased_targets(R2000);
    }

    #[test]
    fn erased_targets_are_filtered_in_r2018() {
        check_erased_targets(R2018);
    }
}

mod attachments {
    use super::*;
    use acadrust::{
        entities::{Insert, Line, PolygonMeshEntity, SubentityData, Vertex2D, Vertex3DPolyline},
        io::dwg::eed_codec::decode_values,
        objects::{Dictionary, ObjectType},
        tables::{AppId, BlockRecord},
        types::Vector3,
        xdata::{ExtendedData, ExtendedDataRecord, XDataValue},
        HandleReservationError,
    };

    const APP: &str = "SUBENTITY_TEST";

    fn xdata(value: XDataValue) -> ExtendedData {
        let mut record = ExtendedDataRecord::new(APP);
        record.add_value(value);
        let mut data = ExtendedData::default();
        data.add_record(record);
        data
    }

    fn read(bytes: &[u8]) -> CadDocument {
        DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
    }

    fn single_reference(
        doc: &mut CadDocument,
        owner: Handle,
        reactor: Option<Handle>,
    ) -> Box<SubentityData> {
        let xdictionary_handle = reactor.is_none().then(|| {
            let mut dictionary = Dictionary::new();
            dictionary.handle = doc.allocate_handle();
            dictionary.owner = owner;
            let handle = dictionary.handle;
            doc.objects.insert(handle, ObjectType::Dictionary(dictionary));
            handle
        });
        Box::new(SubentityData {
            reactors: reactor.into_iter().collect(),
            xdictionary_handle,
            ..SubentityData::default()
        })
    }

    fn check_single_reference(reactor_only: bool) {
        let mut doc = CadDocument::with_version(DxfVersion::AC1018);
        let reactor = reactor_only.then(|| {
            doc.add_entity(EntityType::Line(Line::from_points(
                Vector3::ZERO,
                Vector3::new(1.0, 0.0, 0.0),
            )))
            .unwrap()
        });
        let mut expected = Vec::new();
        for is_3d in [false, true] {
            let vertex = doc.allocate_handle();
            let end = doc.allocate_handle();
            let vertex_data = single_reference(&mut doc, vertex, reactor);
            let end_data = single_reference(&mut doc, end, reactor);
            let vertex_dictionary = vertex_data.xdictionary_handle;
            let end_dictionary = end_data.xdictionary_handle;
            let owner = if is_3d {
                let mut p = Polyline3D::new();
                let mut v = Vertex3DPolyline::new(Vector3::ZERO);
                v.handle = vertex;
                v.subentity = Some(vertex_data);
                p.vertices.push(v);
                p.seqend_handle = Some(end);
                p.seqend_data = Some(end_data);
                EntityType::Polyline3D(Box::new(p))
            } else {
                let mut p = Polyline2D::new();
                let mut v = Vertex2D::new(Vector3::ZERO);
                v.handle = vertex;
                v.subentity = Some(vertex_data);
                p.add_vertex(v);
                p.seqend_handle = Some(end);
                p.seqend_data = Some(end_data);
                EntityType::Polyline2D(Box::new(p))
            };
            let owner = doc.add_entity(owner).unwrap();
            expected.push((owner, vertex_dictionary, end_dictionary));
        }
        let back = read(&DwgWriter::write_to_vec(&doc).unwrap());
        for (owner, vertex_dictionary, end_dictionary) in expected {
            let (vertex_data, end_data) = match back.get_entity(owner).unwrap() {
                EntityType::Polyline2D(p) => {
                    (p.vertices[0].subentity.as_deref(), p.seqend_data.as_deref())
                }
                EntityType::Polyline3D(p) => {
                    (p.vertices[0].subentity.as_deref(), p.seqend_data.as_deref())
                }
                _ => panic!("owner {owner} is not a polyline"),
            };
            for (slot, data, dictionary) in [
                ("vertex", vertex_data, vertex_dictionary),
                ("SEQEND", end_data, end_dictionary),
            ] {
                let data =
                    data.unwrap_or_else(|| panic!("{slot} of {owner} lost its only reference"));
                assert_eq!(data.reactors, reactor.as_slice(), "{slot} of {owner}");
                assert_eq!(data.xdictionary_handle, dictionary, "{slot} of {owner}");
                assert!(data.extended_data.is_empty() && data.extended_data.raw_dwg_eed.is_empty());
            }
        }
    }

    #[test]
    fn reactor_only_attachments_survive_read() {
        check_single_reference(true);
    }

    #[test]
    fn dictionary_only_attachments_survive_read() {
        check_single_reference(false);
    }

    #[test]
    fn every_empty_owner_keeps_its_seqend_data() {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        doc.app_ids.add(AppId::new(APP)).unwrap();
        let mut block = BlockRecord::new("EMPTY_SEQUENCE_BLOCK");
        block.handle = doc.allocate_handle();
        block.block_entity_handle = doc.allocate_handle();
        block.block_end_handle = doc.allocate_handle();
        doc.block_records.add(block).unwrap();
        let owners = [
            EntityType::Polyline2D(Box::new(Polyline2D::new())),
            EntityType::Polyline3D(Box::new(Polyline3D::new())),
            EntityType::PolyfaceMesh(Box::new(PolyfaceMesh::new())),
            EntityType::PolygonMesh(PolygonMeshEntity::new()),
            EntityType::Insert(Box::new(Insert::new("EMPTY_SEQUENCE_BLOCK", Vector3::ZERO))),
        ];
        let mut identities = Vec::new();
        for (index, mut owner) in owners.into_iter().enumerate() {
            let end = doc.allocate_handle();
            let (handle, data) = match &mut owner {
                EntityType::Polyline2D(p) => (&mut p.seqend_handle, &mut p.seqend_data),
                EntityType::Polyline3D(p) => (&mut p.seqend_handle, &mut p.seqend_data),
                EntityType::PolyfaceMesh(p) => (&mut p.seqend_handle, &mut p.seqend_data),
                EntityType::PolygonMesh(p) => (&mut p.seqend_handle, &mut p.seqend_data),
                EntityType::Insert(p) => (&mut p.seqend_handle, &mut p.seqend_data),
                _ => panic!("expected a sequence owner"),
            };
            *handle = Some(end);
            let value = i16::try_from(index).unwrap();
            *data = Some(Box::new(SubentityData {
                extended_data: xdata(XDataValue::Integer16(value)),
                ..SubentityData::default()
            }));
            identities.push((doc.add_entity(owner).unwrap(), end, value));
        }

        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let written = scan(&bytes);
        let back = read(&bytes);
        let app_handle = back.app_ids.get(APP).unwrap().handle.value();
        for (owner, end, expected) in identities {
            let (identity, record) = written.snapshot(end.value()).unwrap();
            assert_eq!(identity.0, OBJ_SEQEND);
            assert_eq!(identity.1, owner.value());
            assert!(
                !record.eed_raw.is_empty(),
                "SEQEND {end} was written without data"
            );
            let (handle, data) = match back.get_entity(owner).unwrap() {
                EntityType::Polyline2D(p) if p.vertices.is_empty() => {
                    (p.seqend_handle, &p.seqend_data)
                }
                EntityType::Polyline3D(p) if p.vertices.is_empty() => {
                    (p.seqend_handle, &p.seqend_data)
                }
                EntityType::PolyfaceMesh(p) if p.vertices.is_empty() && p.faces.is_empty() => {
                    (p.seqend_handle, &p.seqend_data)
                }
                EntityType::PolygonMesh(p) if p.vertices.is_empty() => {
                    (p.seqend_handle, &p.seqend_data)
                }
                EntityType::Insert(p) if p.attributes.is_empty() => {
                    (p.seqend_handle, &p.seqend_data)
                }
                _ => panic!("expected an empty owner for SEQEND {end}"),
            };
            assert_eq!(handle, Some(end));
            let data = data
                .as_deref()
                .unwrap_or_else(|| panic!("SEQEND {end} of {owner} lost its data"));
            assert_eq!(data.extended_data.raw_dwg_eed, record.eed_raw, "SEQEND {end}");
            let [(app, payload)] = data.extended_data.raw_dwg_eed.as_slice() else {
                panic!("expected one extended-data record on SEQEND {end}");
            };
            assert_eq!(*app, app_handle, "application on SEQEND {end}");
            let values = decode_values(payload, true, |_| None).expect("valid SEQEND extended data");
            assert_eq!(
                values,
                [XDataValue::Integer16(expected)],
                "extended data on SEQEND {end} of {owner}"
            );
        }
    }

    fn reservation_cases(data: SubentityData, mut check: impl FnMut(&str, &mut CadDocument)) {
        type Attach = fn(Box<SubentityData>) -> EntityType;
        let slots: [(&str, Attach); 5] = [
            ("2D vertex", |data| {
                let mut p = Polyline2D::new();
                let mut v = Vertex2D::new(Vector3::ZERO);
                v.subentity = Some(data);
                p.add_vertex(v);
                EntityType::Polyline2D(Box::new(p))
            }),
            ("3D vertex", |data| {
                let mut p = Polyline3D::new();
                let mut v = Vertex3DPolyline::new(Vector3::ZERO);
                v.subentity = Some(data);
                p.vertices.push(v);
                EntityType::Polyline3D(Box::new(p))
            }),
            ("2D SEQEND", |data| {
                let mut p = Polyline2D::new();
                p.seqend_data = Some(data);
                EntityType::Polyline2D(Box::new(p))
            }),
            ("3D SEQEND", |data| {
                let mut p = Polyline3D::new();
                p.seqend_data = Some(data);
                EntityType::Polyline3D(Box::new(p))
            }),
            ("INSERT SEQEND", |data| {
                let mut p = Insert::new("*Model_Space", Vector3::ZERO);
                p.seqend_data = Some(data);
                EntityType::Insert(Box::new(p))
            }),
        ];
        for (name, attach) in slots {
            let mut doc = CadDocument::new();
            doc.add_entity(attach(Box::new(data.clone()))).unwrap();
            check(name, &mut doc);
        }
    }

    const REFERENCE: Handle = Handle::new(0x9000);

    fn assert_reference_protected(data: SubentityData) {
        reservation_cases(data, |slot, doc| {
            let reserved = doc.try_reserve_handles(1).unwrap().get(0).unwrap();
            assert!(
                reserved > REFERENCE,
                "{slot} reference {REFERENCE} was not protected"
            );
        });
    }

    #[test]
    fn reservation_protects_subentity_reactor_handles() {
        assert_reference_protected(SubentityData {
            reactors: vec![REFERENCE],
            ..SubentityData::default()
        });
    }

    #[test]
    fn reservation_protects_subentity_dictionary_handles() {
        assert_reference_protected(SubentityData {
            xdictionary_handle: Some(REFERENCE),
            ..SubentityData::default()
        });
    }

    #[test]
    fn reservation_protects_subentity_xdata_handles() {
        assert_reference_protected(SubentityData {
            extended_data: xdata(XDataValue::Handle(REFERENCE)),
            ..SubentityData::default()
        });
    }

    #[test]
    fn reservation_refuses_uninspectable_subentity_eed() {
        let mut extended_data = ExtendedData::default();
        extended_data.raw_dwg_eed.push((0x12, vec![1]));
        reservation_cases(
            SubentityData {
                extended_data,
                ..SubentityData::default()
            },
            |slot, doc| {
                let next_handle = doc.next_handle();
                let result = doc.try_reserve_handles(1);
                assert!(
                    matches!(&result, Err(HandleReservationError::UninspectableData { field_path, .. })
                        if field_path.ends_with("extended_data.raw_dwg_eed")),
                    "{slot} should refuse raw EED: {result:?}"
                );
                assert_eq!(doc.next_handle(), next_handle, "{slot} changed the handle seed");
            },
        );
    }

    #[test]
    fn null_dictionary_does_not_make_subentity_data_nonempty() {
        let data = SubentityData {
            xdictionary_handle: Some(Handle::NULL),
            ..SubentityData::default()
        };
        assert!(data.is_empty(), "a null dictionary is not an attachment");
    }
}

mod lifecycle {
    use super::*;
    use acadrust::{
        entities::{Insert, Line, PolygonMeshEntity, SubentityData, Vertex2D},
        io::dwg::eed_codec::decode_values,
        objects::{Dictionary, ObjectType},
        tables::{AppId, BlockRecord},
        xdata::{ExtendedDataRecord, XDataValue},
        DwgReadOptions, DxfError, DxfReader, DxfWriter, Vector3,
    };

    const FIXTURE_APP: &str = "SUBRECORD_TEST";
    const CORNER_APP: &str = "VERTEX_DATA";
    const END_APP: &str = "MARKER_DATA";

    fn data(app: &str, value: i16) -> Box<SubentityData> {
        let mut record = ExtendedDataRecord::new(app);
        record.add_value(XDataValue::Integer16(value));
        let mut data = SubentityData::default();
        data.extended_data.add_record(record);
        Box::new(data)
    }

    fn register(doc: &mut CadDocument, name: &str) -> Handle {
        let mut app = AppId::new(name);
        app.handle = doc.allocate_handle();
        let handle = app.handle;
        doc.app_ids.add(app).unwrap();
        handle
    }

    fn dwg(bytes: &[u8]) -> CadDocument {
        DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
    }

    fn fixture_records(lean: bool) {
        let bytes = include_bytes!("fixtures/subentity-data/subentities-AC1015.dwg");
        let options = DwgReadOptions::default();
        let options = if lean {
            options.without_roundtrip_data()
        } else {
            options
        };
        let doc = DwgReader::from_stream_with_options(Cursor::new(&bytes[..]), options)
            .read()
            .unwrap();
        let Some(EntityType::Polyline2D(p)) = doc.get_entity(Handle::new(CORNER_2D.owner)) else {
            panic!("missing fixture polyline");
        };
        let corner = p
            .vertices
            .iter()
            .find(|v| v.handle.value() == CORNER_2D.handle)
            .unwrap();
        let app = doc.app_ids.get(FIXTURE_APP).unwrap().handle.value();
        for (xd, text) in [
            (
                &corner.subentity.as_ref().unwrap().extended_data,
                "corner of a 2D polyline",
            ),
            (
                &p.seqend_data.as_ref().unwrap().extended_data,
                "end of a 2D polyline",
            ),
        ] {
            let record = xd.get_record(FIXTURE_APP);
            assert_eq!(
                record.map(|record| record.values.as_slice()),
                Some([XDataValue::String(text.into()), XDataValue::Integer16(7)].as_slice()),
                "{text} has no matching structured data",
            );
            assert_eq!(
                xd.raw_dwg_eed.iter().any(|(id, _)| *id == app),
                !lean,
                "{text} raw data"
            );
        }
    }

    #[test]
    fn reads_structured_vertex_and_end_records() {
        fixture_records(false);
    }

    #[test]
    fn lean_read_preserves_records_without_raw_vertex_and_end_data() {
        fixture_records(true);
    }

    fn oversized_record(marker: bool) {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        register(&mut doc, CORNER_APP);
        let handle = doc.allocate_handle();
        let mut p = Polyline2D::new();
        let mut record = ExtendedDataRecord::new(CORNER_APP);
        record.values = vec![XDataValue::Integer16(5); 11_000];
        let mut oversized = Box::<SubentityData>::default();
        oversized.extended_data.add_record(record);
        if marker {
            p.seqend_handle = Some(handle);
            p.seqend_data = Some(oversized);
        } else {
            let mut vertex = Vertex2D::new(Vector3::ZERO);
            vertex.handle = handle;
            vertex.subentity = Some(oversized);
            p.add_vertex(vertex);
        }
        doc.add_entity(EntityType::Polyline2D(Box::new(p))).unwrap();
        let err = DwgWriter::write_to_vec(&doc).expect_err("oversized subentity XDATA was accepted");
        let expected = format!(
            "XDATA of {CORNER_APP} on {handle} encodes to 33000 bytes; a DWG XDATA block holds at most 32767"
        );
        assert!(matches!(&err, DxfError::Encoding(message) if message == &expected), "{err:?}");
    }

    #[test]
    fn rejects_oversized_vertex_data() {
        oversized_record(false);
    }

    #[test]
    fn rejects_oversized_seqend_data() {
        oversized_record(true);
    }

    fn version_lock_fixture() -> CadDocument {
        dwg(include_bytes!("fixtures/subentity-data/subentities-AC1032.dwg"))
    }

    #[test]
    fn raw_subentity_data_locks_the_source_format() {
        assert!(
            version_lock_fixture().has_version_locked_data(DxfVersion::AC1015),
            "raw vertex and SEQEND data did not lock the source format"
        );
    }

    #[test]
    fn fixture_without_subentity_data_is_not_version_locked() {
        let mut doc = version_lock_fixture();
        for entity in doc.entities_mut() {
            match entity {
                EntityType::Polyline2D(p) => {
                    p.seqend_data = None;
                    p.vertices.iter_mut().for_each(|v| v.subentity = None);
                }
                EntityType::Polyline3D(p) => {
                    p.seqend_data = None;
                    p.vertices.iter_mut().for_each(|v| v.subentity = None);
                }
                EntityType::PolyfaceMesh(p) => p.seqend_data = None,
                EntityType::PolygonMesh(p) => p.seqend_data = None,
                EntityType::Insert(p) => p.seqend_data = None,
                _ => {}
            }
        }
        assert!(!doc.has_version_locked_data(DxfVersion::AC1015));
    }

    #[test]
    fn application_census_counts_vertex_and_end_records() {
        let mut doc = CadDocument::new();
        let corner_app = register(&mut doc, CORNER_APP);
        let end_app = register(&mut doc, END_APP);
        let mut p = Polyline2D::new();
        let mut v = Vertex2D::new(Vector3::ZERO);
        v.subentity = Some(data(CORNER_APP, 2));
        p.add_vertex(v);
        p.seqend_data = Some(data(END_APP, 3));
        doc.add_entity(EntityType::Polyline2D(Box::new(p))).unwrap();
        let unused = doc.unused_app_ids();
        assert!(
            !unused.contains(&corner_app) && !unused.contains(&end_app),
            "subentity application(s) reported unused: {unused:?}"
        );
    }

    fn seqend(records: &Records, owner: Handle) -> (u64, &AttachedData) {
        let mut ends = records
            .subentities
            .iter()
            .filter(|(_, record)| record.kind == OBJ_SEQEND && record.owner == owner.value());
        let (&handle, end) = ends
            .next()
            .unwrap_or_else(|| panic!("owner {owner} has no SEQEND"));
        assert!(ends.next().is_none(), "owner {owner} has more than one SEQEND");
        (handle, &end.data)
    }

    fn check_value(data: &AttachedData, app: Handle, value: i16) {
        let [record] = data.eed_raw.as_slice() else {
            panic!("expected one EED block: {data:?}");
        };
        assert_eq!(record.0, app.value());
        assert_eq!(
            decode_values(&record.1, true, |_| None),
            Some(vec![XDataValue::Integer16(value)])
        );
    }

    fn check_reassigned_3d_end(clash: bool) {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let app = register(&mut doc, END_APP);
        let marker = doc.allocate_handle();
        let reactor = doc
            .add_entity(EntityType::Line(Line::from_points(
                Vector3::ZERO,
                Vector3::UNIT_X,
            )))
            .unwrap();
        let mut dictionary = Dictionary::new();
        dictionary.handle = doc.allocate_handle();
        dictionary.owner = marker;
        let dictionary_handle = dictionary.handle;
        doc.objects
            .insert(dictionary_handle, ObjectType::Dictionary(dictionary));
        let mut polyline = Polyline3D::from_points(vec![Vector3::ZERO, Vector3::UNIT_X]);
        polyline.seqend_handle = Some(marker);
        if clash {
            doc.add_entity(EntityType::Polyline3D(Box::new(polyline.clone())))
                .unwrap();
        }
        let mut marker_data = data(END_APP, 3);
        marker_data.reactors.push(reactor);
        marker_data.xdictionary_handle = Some(dictionary_handle);
        polyline.seqend_data = Some(marker_data);
        let owner = doc.add_entity(EntityType::Polyline3D(Box::new(polyline))).unwrap();
        let records = scan(&DwgWriter::write_to_vec(&doc).unwrap());
        let (handle, attachments) = seqend(&records, owner);
        assert_eq!(handle == marker.value(), !clash, "marker handle {handle:X}");
        check_value(attachments, app, 3);
        let expected_reactors: &[u64] = if clash { &[] } else { &[reactor.value()] };
        assert_eq!(
            attachments.reactors, expected_reactors,
            "SEQEND {handle:X} reactors"
        );
        assert_eq!(
            attachments.xdictionary_handle,
            (!clash).then_some(dictionary_handle.value())
        );
    }

    #[test]
    fn reassigned_3d_end_keeps_data_and_drops_old_links() {
        check_reassigned_3d_end(true);
    }

    #[test]
    fn unshared_3d_end_keeps_its_handle_and_all_attachments() {
        check_reassigned_3d_end(false);
    }

    fn polyface_pair() -> (CadDocument, Handle, Handle, [Handle; 2]) {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let app = register(&mut doc, END_APP);
        let marker = doc.allocate_handle();
        let owners = [1, 2].map(|value| {
            let mut p = PolyfaceMesh::new();
            p.seqend_handle = Some(marker);
            p.seqend_data = Some(data(END_APP, value));
            doc.add_entity(EntityType::PolyfaceMesh(Box::new(p))).unwrap()
        });
        (doc, app, marker, owners)
    }

    #[test]
    fn duplicate_polyface_end_handles_keep_each_owners_data() {
        let (doc, app, first_handle, owners) = polyface_pair();
        let records = scan(&DwgWriter::write_to_vec(&doc).unwrap());
        let (first, a) = seqend(&records, owners[0]);
        let (second, b) = seqend(&records, owners[1]);
        assert_eq!(first, first_handle.value());
        assert_ne!(first, second);
        check_value(a, app, 1);
        check_value(b, app, 2);
    }

    #[test]
    fn a_new_polyface_end_does_not_take_the_highest_existing_marker() {
        let (mut doc, app, first_handle, owners) = polyface_pair();
        let mut mesh = PolyfaceMesh::new();
        mesh.seqend_data = Some(data(END_APP, 3));
        let third_owner = doc.add_entity(EntityType::PolyfaceMesh(Box::new(mesh))).unwrap();
        let highest = Handle::new(doc.next_handle());
        let Some(EntityType::PolyfaceMesh(mesh)) = doc.get_entity_mut(third_owner) else {
            panic!("missing third polyface mesh");
        };
        mesh.seqend_handle = Some(highest);
        let records = scan(&DwgWriter::write_to_vec(&doc).unwrap());

        let (first, a) = seqend(&records, owners[0]);
        let (second, b) = seqend(&records, owners[1]);
        let (third, c) = seqend(&records, third_owner);
        assert_eq!(first, first_handle.value());
        assert_eq!(third, highest.value());
        assert!(
            second > third,
            "new end {second:X} is not above existing end {third:X}"
        );
        check_value(a, app, 1);
        check_value(b, app, 2);
        check_value(c, app, 3);
    }

    fn unregistered_corner() -> (CadDocument, Handle) {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let mut p = Polyline2D::new();
        let mut v = Vertex2D::new(Vector3::ZERO);
        v.handle = doc.allocate_handle();
        let handle = v.handle;
        v.subentity = Some(data(CORNER_APP, 4));
        p.add_vertex(v);
        doc.add_entity(EntityType::Polyline2D(Box::new(p))).unwrap();
        (doc, handle)
    }

    #[test]
    fn dxf_does_not_register_an_application_used_only_by_a_corner() {
        let (doc, _) = unregistered_corner();
        let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
        let back = DxfReader::from_reader(Cursor::new(bytes))
            .unwrap()
            .read()
            .unwrap();
        assert!(back.app_ids.get(CORNER_APP).is_none());
    }

    fn insert_with_seqend_data(with_data: bool) -> (CadDocument, Handle, Handle) {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let app = register(&mut doc, END_APP);
        let mut block = BlockRecord::new("END_MARKER_BLOCK");
        block.handle = doc.allocate_handle();
        block.block_entity_handle = doc.allocate_handle();
        block.block_end_handle = doc.allocate_handle();
        doc.block_records.add(block).unwrap();
        let mut insert = Insert::new("END_MARKER_BLOCK", Vector3::ZERO);
        insert.seqend_data = with_data.then(|| data(END_APP, 5));
        let owner = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
        (doc, owner, app)
    }

    #[test]
    fn dwg_writes_an_insert_sequence_for_data_without_an_explicit_handle() {
        let (doc, owner, app) = insert_with_seqend_data(true);
        let records = scan(&DwgWriter::write_to_vec(&doc).unwrap());
        check_value(seqend(&records, owner).1, app, 5);
    }

    #[test]
    fn dwg_does_not_write_a_sequence_for_a_plain_insert() {
        let (doc, owner, _) = insert_with_seqend_data(false);
        let records = scan(&DwgWriter::write_to_vec(&doc).unwrap());
        assert!(!records
            .subentities
            .values()
            .any(|r| r.kind == OBJ_SEQEND && r.owner == owner.value()));
    }

    #[test]
    fn dxf_does_not_write_an_insert_sequence_for_data_alone() {
        let (doc, _, _) = insert_with_seqend_data(true);
        let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(!text.lines().any(|line| line == "SEQEND"));
    }

    fn line_reactor_to_end(polyface: bool) {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let end = doc.allocate_handle();
        let owner = if polyface {
            let mut mesh = PolyfaceMesh::new();
            mesh.seqend_handle = Some(end);
            EntityType::PolyfaceMesh(Box::new(mesh))
        } else {
            let mut mesh = PolygonMeshEntity::new();
            mesh.seqend_handle = Some(end);
            EntityType::PolygonMesh(mesh)
        };
        doc.add_entity(owner).unwrap();
        let mut line = Line::from_points(Vector3::ZERO, Vector3::UNIT_X);
        line.common.extras_mut().reactors.push(end);
        let handle = doc.add_entity(EntityType::Line(line)).unwrap();
        let back = dwg(&DwgWriter::write_to_vec(&doc).unwrap());
        assert_eq!(
            back.get_entity(handle).unwrap().common().reactors(),
            [end],
            "LINE lost reactor to SEQEND"
        );
    }

    #[test]
    fn line_reactor_to_polyface_end_survives() {
        line_reactor_to_end(true);
    }

    #[test]
    fn line_reactor_to_polygon_mesh_end_survives() {
        line_reactor_to_end(false);
    }

    mod repair {
        use super::*;
        use acadrust::entities::Vertex3DPolyline;

        #[test]
        fn copied_2d_polyline_reassigns_vertices_and_marker_without_source_links() {
            let fixture = include_bytes!("fixtures/subentity-data/subentities-AC1032.dwg");
            let original = scan(fixture);
            let mut doc = dwg(fixture);
            let source_owner = Handle::new(CORNER_2D.owner);
            let mut copy = doc.get_entity(source_owner).unwrap().clone();
            copy.common_mut().handle = Handle::NULL;
            let copy_owner = doc.add_entity(copy).unwrap();
            let written = scan(&DwgWriter::write_to_vec(&doc).unwrap());

            for record in [&CORNER_2D, &CORNER_2D_DATA, &END_2D] {
                check_attachment(record, &original, &written);
            }
            let copied: Vec<_> = written
                .subentities
                .iter()
                .filter(|(_, r)| r.owner == copy_owner.value())
                .collect();
            let source: Vec<_> = original
                .subentities
                .values()
                .filter(|r| r.owner == source_owner.value())
                .collect();
            assert_eq!(copied.len(), source.len());
            for (_, r) in copied {
                assert!(
                    r.data.reactors.is_empty(),
                    "copied record kept source reactors"
                );
                assert_eq!(
                    r.data.xdictionary_handle, None,
                    "copied record kept source dictionary"
                );
            }
            for r in source {
                assert_eq!(
                    written
                        .subentities
                        .values()
                        .filter(|copy| {
                            copy.owner == copy_owner.value()
                                && copy.kind == r.kind
                                && copy.data.eed_raw == r.data.eed_raw
                        })
                        .count(),
                    1,
                    "copied record lost its extended data",
                );
            }
        }

        fn copied_marker_drops_links(marker: &MarkedRecord) {
            let fixture = include_bytes!("fixtures/subentity-data/subentities-AC1032.dwg");
            let original = scan(fixture);
            let mut doc = dwg(fixture);
            let mut copy = doc.get_entity(Handle::new(marker.owner)).unwrap().clone();
            copy.common_mut().handle = Handle::NULL;
            match &mut copy {
                EntityType::Insert(i) => i.attributes.clear(),
                EntityType::PolygonMesh(p) => p.vertices.clear(),
                EntityType::PolyfaceMesh(p) => {
                    p.vertices.clear();
                    p.faces.clear();
                }
                _ => panic!("fixture has no sequence owner at {:X}", marker.owner),
            }
            let owner = doc.add_entity(copy).unwrap();
            let written = scan(&DwgWriter::write_to_vec(&doc).unwrap());
            check_attachment(marker, &original, &written);
            let (handle, data) = seqend(&written, owner);
            assert_ne!(handle, marker.handle);
            let (_, source) = original.snapshot(marker.handle).unwrap();
            assert_eq!(data.eed_raw, source.eed_raw);
            assert!(
                data.reactors.is_empty(),
                "copied marker kept source reactors"
            );
            assert_eq!(
                data.xdictionary_handle, None,
                "copied marker kept source dictionary"
            );
        }

        #[test]
        fn copied_insert_marker_keeps_data_without_source_links() {
            copied_marker_drops_links(&END_INSERT);
        }

        #[test]
        fn copied_polygon_marker_keeps_data_without_source_links() {
            copied_marker_drops_links(&END_MESH);
        }

        #[test]
        fn copied_polyface_marker_keeps_data_without_source_links() {
            copied_marker_drops_links(&END_POLYFACE);
        }

        #[derive(Clone, Copy, Debug)]
        enum Slot {
            Vertex2D,
            Vertex3D,
            End2D,
            End3D,
            PolygonEnd,
            PolyfaceEnd,
            InsertEnd,
        }

        impl Slot {
            fn drawing(self) -> (CadDocument, Handle, Handle) {
                let (mut doc, owner) = if matches!(self, Self::InsertEnd) {
                    let (doc, owner, _) = insert_with_seqend_data(false);
                    (doc, owner)
                } else {
                    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
                    register(&mut doc, END_APP);
                    let entity = match self {
                        Self::Vertex2D | Self::End2D => {
                            let mut p = Polyline2D::new();
                            if matches!(self, Self::Vertex2D) {
                                p.add_vertex(Vertex2D::new(Vector3::ZERO));
                            }
                            EntityType::Polyline2D(Box::new(p))
                        }
                        Self::Vertex3D | Self::End3D => {
                            let mut p = Polyline3D::new();
                            if matches!(self, Self::Vertex3D) {
                                p.vertices.push(Vertex3DPolyline::new(Vector3::ZERO));
                            }
                            EntityType::Polyline3D(Box::new(p))
                        }
                        Self::PolygonEnd => EntityType::PolygonMesh(PolygonMeshEntity::new()),
                        Self::PolyfaceEnd => EntityType::PolyfaceMesh(Box::new(PolyfaceMesh::new())),
                        Self::InsertEnd => panic!("INSERT needs a block definition"),
                    };
                    let owner = doc.add_entity(entity).unwrap();
                    (doc, owner)
                };
                let held = doc.allocate_handle();
                let entity = doc.get_entity_mut(owner).unwrap();
                let metadata = match (self, entity) {
                    (Self::Vertex2D, EntityType::Polyline2D(p)) => {
                        p.vertices[0].handle = held;
                        &mut p.vertices[0].subentity
                    }
                    (Self::Vertex3D, EntityType::Polyline3D(p)) => {
                        p.vertices[0].handle = held;
                        &mut p.vertices[0].subentity
                    }
                    (Self::End2D, EntityType::Polyline2D(p)) => {
                        p.seqend_handle = Some(held);
                        &mut p.seqend_data
                    }
                    (Self::End3D, EntityType::Polyline3D(p)) => {
                        p.seqend_handle = Some(held);
                        &mut p.seqend_data
                    }
                    (Self::PolygonEnd, EntityType::PolygonMesh(p)) => {
                        p.seqend_handle = Some(held);
                        &mut p.seqend_data
                    }
                    (Self::PolyfaceEnd, EntityType::PolyfaceMesh(p)) => {
                        p.seqend_handle = Some(held);
                        &mut p.seqend_data
                    }
                    (Self::InsertEnd, EntityType::Insert(p)) => {
                        p.seqend_handle = Some(held);
                        &mut p.seqend_data
                    }
                    _ => panic!("unexpected owner for {self:?}"),
                };
                *metadata = Some(data(END_APP, 19));
                (doc, owner, held)
            }

            fn metadata(self, entity: &mut EntityType) -> &mut SubentityData {
                let data = match (self, entity) {
                    (Self::Vertex2D, EntityType::Polyline2D(p)) => &mut p.vertices[0].subentity,
                    (Self::Vertex3D, EntityType::Polyline3D(p)) => &mut p.vertices[0].subentity,
                    (Self::End2D, EntityType::Polyline2D(p)) => &mut p.seqend_data,
                    (Self::End3D, EntityType::Polyline3D(p)) => &mut p.seqend_data,
                    (Self::PolygonEnd, EntityType::PolygonMesh(p)) => &mut p.seqend_data,
                    (Self::PolyfaceEnd, EntityType::PolyfaceMesh(p)) => &mut p.seqend_data,
                    (Self::InsertEnd, EntityType::Insert(p)) => &mut p.seqend_data,
                    _ => panic!("unexpected owner for {self:?}"),
                };
                data.as_deref_mut().unwrap()
            }

            fn kind(self) -> i16 {
                match self {
                    Self::Vertex2D => OBJ_VERTEX_2D,
                    Self::Vertex3D => OBJ_VERTEX_3D,
                    _ => OBJ_SEQEND,
                }
            }
        }

        #[test]
        fn compact_record_lifecycle_covers_both_vertices_and_all_five_markers() {
            for slot in [
                Slot::Vertex2D,
                Slot::Vertex3D,
                Slot::End2D,
                Slot::End3D,
                Slot::PolygonEnd,
                Slot::PolyfaceEnd,
                Slot::InsertEnd,
            ] {
                let (mut doc, owner, held) = slot.drawing();
                let bytes = DwgWriter::write_to_vec(&doc).unwrap();
                let back = dwg(&bytes);
                let app = back.app_ids.get(END_APP).expect("registered application");
                let records = scan(&bytes);
                let (identity, written) = records
                    .snapshot(held.value())
                    .unwrap_or_else(|| panic!("{slot:?} missing at {held}"));
                assert_eq!(
                    (identity.0, identity.1),
                    (slot.kind(), owner.value()),
                    "{slot:?}"
                );
                check_value(written, app.handle, 19);
                assert!(
                    back.has_version_locked_data(DxfVersion::AC1015),
                    "{slot:?} raw data did not lock the source format"
                );
                assert!(
                    !back.unused_app_ids().contains(&app.handle),
                    "{slot:?} application was counted as unused"
                );

                let mut large = ExtendedDataRecord::new("OVERSIZED_DATA");
                large.values = vec![XDataValue::Integer16(5); 11_000];
                slot.metadata(doc.get_entity_mut(owner).unwrap())
                    .extended_data
                    .add_record(large);
                let result = DwgWriter::write_to_vec(&doc);
                assert!(
                    matches!(&result, Err(DxfError::Encoding(message)) if message.contains("33000 bytes")),
                    "{slot:?} did not reject oversized extended data"
                );
            }
        }

        #[test]
        fn read_insert_with_retained_raw_bytes_is_encoded_when_it_gains_marker_data() {
            let (source, owner, _) = insert_with_seqend_data(false);
            let mut doc = dwg(&DwgWriter::write_to_vec(&source).unwrap());
            let app = doc.app_ids.get(END_APP).unwrap().handle;
            let raw = std::sync::Arc::clone(
                doc.get_entity(owner)
                    .unwrap()
                    .common()
                    .raw_record
                    .as_ref()
                    .expect("raw INSERT"),
            );
            let Some(EntityType::Insert(insert)) = doc.get_entity_mut(owner) else {
                panic!("missing source INSERT");
            };
            assert!(insert.attributes.is_empty() && insert.seqend_handle.is_none());
            insert.seqend_data = Some(data(END_APP, 18));
            // Keep the original bytes available to exercise the writer's
            // compound-record decision independently of mutable access.
            insert.common.raw_record = Some(raw);
            let records = scan(&DwgWriter::write_to_vec(&doc).unwrap());
            check_value(seqend(&records, owner).1, app, 18);
        }
    }
}

mod handle_sweep {
    use super::*;
    use acadrust::{
        entities::{
            AttributeEntity, EntityCommon, Insert, Line, PolyfaceFace, PolyfaceVertex,
            PolygonMeshEntity, PolygonMeshVertex, SubentityData, Vertex2D, Vertex3DPolyline,
        },
        io::dwg::{
            dwg_stream_readers::{
                bit_reader::DwgBitReader,
                object_reader::common::OBJ_ATTRIB,
            },
            eed_codec::decode_values,
            DwgVersion,
        },
        objects::{Dictionary, ObjectType},
        tables::{AppId, BlockRecord},
        xdata::{ExtendedData, ExtendedDataRecord, XDataValue},
        DwgReadOptions, Vector3,
    };
    use std::collections::BTreeSet;

    const CHILD_APP: &str = "SWEEP_CHILD";
    const OWNERS: [Owner; 5] = [
        Owner::Polyline2D,
        Owner::Polyline3D,
        Owner::Polygon,
        Owner::Polyface,
        Owner::Insert,
    ];
    const WRITERS: [Writer; 2] = [Writer::Standard, Writer::NoLz77];

    #[derive(Clone, Copy, Debug)]
    enum Owner {
        Polyline2D,
        Polyline3D,
        Polygon,
        Polyface,
        Insert,
    }

    #[derive(Clone, Copy, Debug)]
    enum Writer {
        Standard,
        NoLz77,
    }

    impl Writer {
        fn write(self, doc: &CadDocument) -> acadrust::Result<Vec<u8>> {
            match self {
                Self::Standard => DwgWriter::write_to_vec(doc),
                Self::NoLz77 => {
                    let mut output = Cursor::new(Vec::new());
                    DwgWriter::write_to_writer_no_lz77(&mut output, doc)?;
                    Ok(output.into_inner())
                }
            }
        }
    }

    fn put_data(data: &mut ExtendedData, app: &str, value: i16) {
        let mut record = ExtendedDataRecord::new(app);
        record.add_value(XDataValue::Integer16(value));
        data.add_record(record);
    }

    fn compact_data(value: i16) -> Box<SubentityData> {
        let mut metadata = Box::<SubentityData>::default();
        put_data(&mut metadata.extended_data, CHILD_APP, value);
        metadata
    }

    fn set_child(common: &mut EntityCommon, handle: Handle, value: i16) {
        common.handle = handle;
        put_data(&mut common.extras_mut().extended_data, CHILD_APP, value);
    }

    impl Owner {
        fn child_kinds(self) -> &'static [i16] {
            match self {
                Self::Polyline2D => &[OBJ_VERTEX_2D; 2],
                Self::Polyline3D => &[OBJ_VERTEX_3D; 2],
                Self::Polygon => &[OBJ_VERTEX_MESH; 4],
                Self::Polyface => &[
                    OBJ_VERTEX_PFACE,
                    OBJ_VERTEX_PFACE,
                    OBJ_VERTEX_PFACE,
                    OBJ_VERTEX_PFACE_FACE,
                ],
                Self::Insert => &[OBJ_ATTRIB; 2],
            }
        }

        fn entity(self, marker: Handle, children: &[Handle], value: i16) -> EntityType {
            let payload = |index| value + i16::try_from(index).unwrap() + 1;
            let points = [
                Vector3::ZERO,
                Vector3::UNIT_X,
                Vector3::UNIT_Y,
                Vector3::new(1.0, 1.0, 0.0),
            ];
            match self {
                Self::Polyline2D => {
                    let mut p = Polyline2D::new();
                    p.seqend_handle = Some(marker);
                    p.seqend_data = Some(compact_data(value));
                    for (index, &handle) in children.iter().enumerate() {
                        let mut v = Vertex2D::new(points[index]);
                        v.handle = handle;
                        v.subentity = Some(compact_data(payload(index)));
                        p.add_vertex(v);
                    }
                    EntityType::Polyline2D(Box::new(p))
                }
                Self::Polyline3D => {
                    let mut p = Polyline3D::new();
                    p.seqend_handle = Some(marker);
                    p.seqend_data = Some(compact_data(value));
                    for (index, &handle) in children.iter().enumerate() {
                        let mut v = Vertex3DPolyline::new(points[index]);
                        v.handle = handle;
                        v.subentity = Some(compact_data(payload(index)));
                        p.vertices.push(v);
                    }
                    EntityType::Polyline3D(Box::new(p))
                }
                Self::Polygon => {
                    let mut p = PolygonMeshEntity::new();
                    p.m_vertex_count = 2;
                    p.n_vertex_count = 2;
                    p.seqend_handle = Some(marker);
                    p.seqend_data = Some(compact_data(value));
                    for (index, &handle) in children.iter().enumerate() {
                        let mut v = PolygonMeshVertex::new();
                        v.location = points[index];
                        set_child(&mut v.common, handle, payload(index));
                        p.vertices.push(v);
                    }
                    EntityType::PolygonMesh(p)
                }
                Self::Polyface => {
                    let mut p = PolyfaceMesh::new();
                    p.seqend_handle = Some(marker);
                    p.seqend_data = Some(compact_data(value));
                    for (index, &handle) in children[..3].iter().enumerate() {
                        let mut vertex = PolyfaceVertex::new(points[index]);
                        set_child(&mut vertex.common, handle, payload(index));
                        p.add_vertex(vertex);
                    }
                    let mut face = PolyfaceFace::triangle(1, 2, 3);
                    set_child(&mut face.common, children[3], payload(3));
                    p.add_face(face);
                    EntityType::PolyfaceMesh(Box::new(p))
                }
                Self::Insert => {
                    let mut insert = Insert::new("SWEEP_BLOCK", Vector3::ZERO);
                    insert.seqend_handle = Some(marker);
                    insert.seqend_data = Some(compact_data(value));
                    for (index, &handle) in children.iter().enumerate() {
                        let mut att =
                            AttributeEntity::new(format!("ATTR{index}"), format!("value {index}"));
                        set_child(&mut att.common, handle, payload(index));
                        insert.attributes.push(att);
                    }
                    EntityType::Insert(Box::new(insert))
                }
            }
        }
    }

    fn read(bytes: &[u8], options: DwgReadOptions) -> CadDocument {
        DwgReader::from_stream_with_options(Cursor::new(bytes), options)
            .read()
            .unwrap()
    }

    fn check_value(data: &ExtendedData, app: Handle, value: i16, case: &str) {
        let [record] = data.raw_dwg_eed.as_slice() else {
            panic!("{case}: expected one EED block, got {:?}", data.raw_dwg_eed);
        };
        assert_eq!(record.0, app.value(), "{case}: application handle");
        assert_eq!(
            decode_values(&record.1, true, |_| None),
            Some(vec![XDataValue::Integer16(value)]),
            "{case}: payload"
        );
    }

    struct Links {
        reactor: Handle,
        dictionaries: Vec<Handle>,
    }

    impl Links {
        fn new(doc: &mut CadDocument, children: &[Handle], marker: Handle) -> Self {
            let reactor = doc
                .add_entity(EntityType::Line(Line::from_points(
                    Vector3::ZERO,
                    Vector3::UNIT_X,
                )))
                .unwrap();
            let dictionaries = children
                .iter()
                .copied()
                .chain([marker])
                .map(|owner| {
                    let mut dictionary = Dictionary::new();
                    dictionary.handle = doc.allocate_handle();
                    dictionary.owner = owner;
                    let handle = dictionary.handle;
                    doc.objects.insert(handle, ObjectType::Dictionary(dictionary));
                    handle
                })
                .collect();
            Self {
                reactor,
                dictionaries,
            }
        }

        fn assign(&self, entity: &mut EntityType) {
            let mut dictionaries = self.dictionaries.iter().copied();
            let mut set = |reactors: &mut Vec<Handle>, dictionary: &mut Option<Handle>| {
                reactors.push(self.reactor);
                *dictionary = Some(dictionaries.next().unwrap());
            };
            let mut compact = |data: &mut Option<Box<SubentityData>>| {
                let data = data.as_deref_mut().unwrap();
                set(&mut data.reactors, &mut data.xdictionary_handle);
            };
            let marker = match entity {
                EntityType::Polyline2D(p) => {
                    for v in &mut p.vertices {
                        compact(&mut v.subentity);
                    }
                    &mut p.seqend_data
                }
                EntityType::Polyline3D(p) => {
                    for v in &mut p.vertices {
                        compact(&mut v.subentity);
                    }
                    &mut p.seqend_data
                }
                EntityType::PolygonMesh(p) => {
                    for v in &mut p.vertices {
                        let extras = v.common.extras_mut();
                        set(&mut extras.reactors, &mut extras.xdictionary_handle);
                    }
                    &mut p.seqend_data
                }
                EntityType::PolyfaceMesh(p) => {
                    for common in p
                        .vertices
                        .iter_mut()
                        .map(|v| &mut v.common)
                        .chain(p.faces.iter_mut().map(|f| &mut f.common))
                    {
                        let extras = common.extras_mut();
                        set(&mut extras.reactors, &mut extras.xdictionary_handle);
                    }
                    &mut p.seqend_data
                }
                EntityType::Insert(p) => {
                    for a in &mut p.attributes {
                        let extras = a.common.extras_mut();
                        set(&mut extras.reactors, &mut extras.xdictionary_handle);
                    }
                    &mut p.seqend_data
                }
                _ => panic!("expected a compound entity"),
            };
            let data = marker.as_deref_mut().unwrap();
            set(&mut data.reactors, &mut data.xdictionary_handle);
        }
    }

    struct ExpectedOwner<'a> {
        owner: Handle,
        kind: Owner,
        marker: Handle,
        children: &'a [Handle],
        value: i16,
        links: Option<&'a Links>,
    }

    impl ExpectedOwner<'_> {
        fn check(
            &self,
            doc: &CadDocument,
            records: &Records,
            app: Handle,
            renewed: bool,
            case: &str,
        ) {
            let Self {
                owner,
                kind,
                marker,
                children,
                value,
                links,
            } = *self;
            let check_record = |handle: Handle,
                                kind,
                                index: usize,
                                data: &ExtendedData,
                                reactors: &[Handle],
                                dictionary: Option<Handle>| {
                let context = format!("{case}, owner {owner}, record {handle}");
                assert_eq!(
                    records.kinds.get(&handle.value()),
                    Some(&kind),
                    "{context}: record kind",
                );
                if kind != OBJ_ATTRIB {
                    let (identity, attachments) = records.snapshot(handle.value()).unwrap();
                    assert_eq!(identity.1, owner.value(), "{context}: record owner");
                    assert!(
                        attachments.reactors.iter().copied().eq(reactors.iter().map(|h| h.value())),
                        "{context}: written reactors",
                    );
                    assert_eq!(
                        attachments.xdictionary_handle,
                        dictionary.as_ref().map(Handle::value),
                        "{context}: written dictionary",
                    );
                }
                let payload = if kind == OBJ_SEQEND {
                    value
                } else {
                    value + i16::try_from(index).unwrap() + 1
                };
                check_value(data, app, payload, &context);
                let expected_reactor = links.map(|links| links.reactor);
                assert_eq!(reactors, expected_reactor.as_slice(), "{context}: reactor");
                assert_eq!(
                    dictionary,
                    links.map(|links| links.dictionaries[index]),
                    "{context}: dictionary",
                );
            };
            let mut seen = [false; 4];
            let mut renewed_index = 0;
            let mut check_child = |handle: Handle,
                                   data: &ExtendedData,
                                   reactors: &[Handle],
                                   dictionary: Option<Handle>| {
                let index = if renewed && matches!(kind, Owner::Polyline2D) {
                    assert!(
                        !children.contains(&handle),
                        "{case}: 2D vertex {handle} was not renewed",
                    );
                    let index = renewed_index;
                    renewed_index += 1;
                    index
                } else {
                    // ATTRIBs can come back handle-sorted.
                    children
                        .iter()
                        .position(|expected| *expected == handle)
                        .unwrap_or_else(|| panic!("{case}: owner {owner} has unexpected child {handle}"))
                };
                assert!(index < children.len() && !seen[index], "{case}: unexpected child {handle}");
                seen[index] = true;
                check_record(handle, kind.child_kinds()[index], index, data, reactors, dictionary);
            };
            let mut compact_child = |handle, data: Option<&SubentityData>| {
                let data = data.expect("child metadata");
                check_child(handle, &data.extended_data, &data.reactors, data.xdictionary_handle);
            };
            let entity = doc
                .get_entity(owner)
                .unwrap_or_else(|| panic!("{case}: lost owner {owner}"));
            let (actual, metadata) = match (kind, entity) {
                (Owner::Polyline2D, EntityType::Polyline2D(p)) => {
                    for child in &p.vertices {
                        compact_child(child.handle, child.subentity.as_deref());
                    }
                    (p.seqend_handle, p.seqend_data.as_deref())
                }
                (Owner::Polyline3D, EntityType::Polyline3D(p)) => {
                    for child in &p.vertices {
                        compact_child(child.handle, child.subentity.as_deref());
                    }
                    (p.seqend_handle, p.seqend_data.as_deref())
                }
                (Owner::Polygon, EntityType::PolygonMesh(p)) => {
                    for child in &p.vertices {
                        let common = &child.common;
                        check_child(
                            common.handle,
                            &common.extended_data(),
                            &common.reactors(),
                            common.xdictionary_handle(),
                        );
                    }
                    (p.seqend_handle, p.seqend_data.as_deref())
                }
                (Owner::Polyface, EntityType::PolyfaceMesh(p)) => {
                    for common in p
                        .vertices
                        .iter()
                        .map(|v| &v.common)
                        .chain(p.faces.iter().map(|f| &f.common))
                    {
                        check_child(
                            common.handle,
                            &common.extended_data(),
                            &common.reactors(),
                            common.xdictionary_handle(),
                        );
                    }
                    (p.seqend_handle, p.seqend_data.as_deref())
                }
                (Owner::Insert, EntityType::Insert(p)) => {
                    for child in &p.attributes {
                        let common = &child.common;
                        assert_eq!(common.owner_handle, owner, "{case}: ATTRIB owner");
                        check_child(
                            common.handle,
                            &common.extended_data(),
                            &common.reactors(),
                            common.xdictionary_handle(),
                        );
                    }
                    (p.seqend_handle, p.seqend_data.as_deref())
                }
                _ => panic!("{case}: owner {owner} changed kind"),
            };
            for (&child, found) in children.iter().zip(seen) {
                assert!(found, "{case}: owner {owner} lost child {child}");
            }
            let actual = actual.unwrap_or_else(|| panic!("{case}: owner {owner} lost SEQEND {marker}"));
            if renewed {
                assert_ne!(actual, marker, "{case}: owner {owner} retained a shared SEQEND");
            } else {
                assert_eq!(actual, marker, "{case}: owner {owner} lost its original SEQEND");
            }
            let data = metadata.expect("SEQEND metadata");
            check_record(
                actual,
                OBJ_SEQEND,
                children.len(),
                &data.extended_data,
                &data.reactors,
                data.xdictionary_handle,
            );
        }
    }

    fn check_unique_handles(bytes: &[u8], count: usize, case: &str) {
        let mut reader = DwgReader::from_stream(Cursor::new(bytes));
        let header = reader.read_file_header().unwrap();
        let handles = reader.get_section_buffer("AcDb:Handles", &header).unwrap();
        let mut bits = DwgBitReader::new(
            handles,
            DwgVersion::from_dxf_version(DxfVersion::AC1021).unwrap(),
            DxfVersion::AC1021,
        );
        let mut seen = BTreeSet::new();
        loop {
            let start = bits.position();
            let size = u16::from_be_bytes([bits.read_byte(), bits.read_byte()]);
            if size == 2 {
                break;
            }
            assert!((3..=2048).contains(&size), "{case}: invalid handle chunk at {start}");
            let end = start + usize::from(size);
            let mut handle = 0;
            while bits.position() < end {
                handle += bits.read_modular_char();
                assert!(seen.insert(handle), "{case}: duplicate handle {handle:X}");
                bits.read_signed_modular_char();
            }
            assert_eq!(bits.position(), end, "{case}: handle pair crosses chunk boundary");
            bits.advance(2);
        }
        assert_eq!(seen.len(), count, "{case}: record count");
    }

    fn register(doc: &mut CadDocument) -> Handle {
        let mut app = AppId::new(CHILD_APP);
        app.handle = doc.allocate_handle();
        let handle = app.handle;
        doc.app_ids.add(app).unwrap();
        handle
    }

    fn drawing(needs_block: bool) -> (CadDocument, Handle) {
        let mut doc = CadDocument::with_version(DxfVersion::AC1021);
        let app = register(&mut doc);
        if needs_block {
            let mut block = BlockRecord::new("SWEEP_BLOCK");
            block.handle = doc.allocate_handle();
            block.block_entity_handle = doc.allocate_handle();
            block.block_end_handle = doc.allocate_handle();
            doc.block_records.add(block).unwrap();
        }
        (doc, app)
    }

    fn children(doc: &mut CadDocument, kind: Owner) -> Vec<Handle> {
        (0..kind.child_kinds().len())
            .map(|_| doc.allocate_handle())
            .collect()
    }

    fn sweep(kind: Owner) {
        for writer in WRITERS {
            let case = format!("{kind:?}, {writer:?}");
            let (mut doc, app) = drawing(matches!(kind, Owner::Insert));
            let children = children(&mut doc, kind);
            let marker = doc.allocate_handle();
            let links = Links::new(&mut doc, &children, marker);
            let value = 9;
            let mut entity = kind.entity(marker, &children, value);
            links.assign(&mut entity);
            let owner = doc.add_entity(entity).unwrap();
            let expected = ExpectedOwner {
                owner,
                kind,
                marker,
                children: &children,
                value,
                links: Some(&links),
            };
            let write = |doc: &CadDocument| {
                let before = format!("{doc:?}");
                let bytes = writer.write(doc).unwrap_or_else(|err| panic!("{case}: {err}"));
                assert_eq!(format!("{doc:?}"), before, "{case}: caller document changed");
                let records = scan(&bytes);
                check_unique_handles(&bytes, records.kinds.len(), &case);
                let back = read(&bytes, DwgReadOptions::default());
                expected.check(&back, &records, app, false, &case);
                (back, records)
            };
            let (mut back, before) = write(&doc);
            let new_owner = back
                .add_entity(EntityType::Polyline3D(Box::new(Polyline3D::from_points(vec![
                    Vector3::ZERO,
                    Vector3::UNIT_Y,
                ]))))
                .unwrap();
            assert!(
                !before.kinds.contains_key(&new_owner.value()),
                "{case}: new owner reused a handle",
            );
            let (back, after) = write(&back);
            let Some(EntityType::Polyline3D(p)) = back.get_entity(new_owner) else {
                panic!("{case}: missing new 3D polyline");
            };
            assert_eq!(p.vertices.len(), 2, "{case}: new polyline vertices");
            let new_marker = p.seqend_handle.expect("new polyline SEQEND");
            for (handle, kind) in p
                .vertices
                .iter()
                .map(|v| (v.handle, OBJ_VERTEX_3D))
                .chain([(new_marker, OBJ_SEQEND)])
            {
                assert!(
                    !before.kinds.contains_key(&handle.value()),
                    "{case}: new record reused {handle}",
                );
                assert_eq!(
                    after.identity_at(handle.value()),
                    Some((kind, new_owner.value(), Some(OBJ_POLYLINE_3D))),
                    "{case}: new record identity",
                );
            }
        }
    }

    #[test]
    fn shared_marker_is_renewed_for_the_second_owner() {
        for writer in WRITERS {
            for first in OWNERS {
                for second in OWNERS {
                    let case = format!("{first:?} before {second:?}, {writer:?}");
                    let (mut doc, app) =
                        drawing(matches!(first, Owner::Insert) || matches!(second, Owner::Insert));
                    let marker = doc.allocate_handle();
                    let specs = [(first, 9), (second, 25)];
                    let children = [first, second].map(|kind| {
                        // A data-only INSERT must still get its renewed sequence.
                        if matches!(kind, Owner::Insert) {
                            Vec::new()
                        } else {
                            children(&mut doc, kind)
                        }
                    });
                    let expected = std::array::from_fn::<_, 2, _>(|i| {
                        let (kind, value) = specs[i];
                        let children = &children[i];
                        let owner = doc.add_entity(kind.entity(marker, children, value)).unwrap();
                        ExpectedOwner {
                            owner,
                            kind,
                            marker,
                            children,
                            value,
                            links: None,
                        }
                    });
                    let bytes = writer
                        .write(&doc)
                        .unwrap_or_else(|err| panic!("{case}: {err}"));
                    let records = scan(&bytes);
                    check_unique_handles(&bytes, records.kinds.len(), &case);
                    let back = read(&bytes, DwgReadOptions::default());
                    expected[0].check(&back, &records, app, false, &case);
                    expected[1].check(&back, &records, app, true, &case);
                }
            }
        }
    }

    #[test]
    fn heavy_2d_polyline_handle_sweep() {
        sweep(Owner::Polyline2D);
    }

    #[test]
    fn heavy_3d_polyline_handle_sweep() {
        sweep(Owner::Polyline3D);
    }

    #[test]
    fn polygon_mesh_handle_sweep() {
        sweep(Owner::Polygon);
    }

    #[test]
    fn polyface_mesh_handle_sweep() {
        sweep(Owner::Polyface);
    }

    #[test]
    fn insert_handle_sweep() {
        sweep(Owner::Insert);
    }

    #[test]
    fn data_only_insert_does_not_reuse_a_counted_corner_with_stale_header() {
        let (mut doc, app) = drawing(true);
        let mut insert = Insert::new("SWEEP_BLOCK", Vector3::ZERO);
        insert.seqend_data = Some(compact_data(9));
        let insert = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();

        let first = doc.allocate_handle();
        let end = doc.allocate_handle();
        let polyline = doc
            .add_entity(Owner::Polyline3D.entity(end, &[first, Handle::NULL], 25))
            .unwrap();
        let corner = doc.allocate_handle();
        let Some(EntityType::Polyline3D(p)) = doc.get_entity_mut(polyline) else {
            panic!("missing 3D polyline");
        };
        p.vertices[1].handle = corner;
        doc.header.handle_seed = corner.value();
        assert!(doc.clone().allocate_handle() > corner);

        for writer in WRITERS {
            let bytes = writer.write(&doc).unwrap();
            let records = scan(&bytes);
            assert_eq!(
                records.identity_at(corner.value()),
                Some((OBJ_VERTEX_3D, polyline.value(), Some(OBJ_POLYLINE_3D))),
                "{writer:?}: writer allocated over counted vertex {corner}",
            );
            let (marker, record) = records
                .subentities
                .iter()
                .find(|(_, r)| r.kind == OBJ_SEQEND && r.owner == insert.value())
                .unwrap_or_else(|| panic!("{writer:?}: missing INSERT SEQEND"));
            assert_ne!(*marker, corner.value(), "{writer:?}: shared handle");

            for (record, value) in [(&records.subentities[&corner.value()], 27), (record, 9)] {
                let [(written_app, data)] = record.data.eed_raw.as_slice() else {
                    panic!("{writer:?}: expected one XDATA block for record kind {}", record.kind);
                };
                assert_eq!(*written_app, app.value(), "{writer:?}: application");
                assert_eq!(
                    decode_values(data, true, |_| None),
                    Some(vec![XDataValue::Integer16(value)]),
                    "{writer:?}: lost record payload",
                );
            }
        }
    }

    #[test]
    fn decoded_vertex_and_marker_data_does_not_lock_the_source_format() {
        let mut original = CadDocument::with_version(DxfVersion::AC1032);
        register(&mut original);
        let marker = original.allocate_handle();
        let children = [original.allocate_handle(), original.allocate_handle()];
        let owner = original
            .add_entity(Owner::Polyline2D.entity(marker, &children, 40))
            .unwrap();
        let lean = DwgReadOptions::default().without_roundtrip_data();
        let mut doc = read(&DwgWriter::write_to_vec(&original).unwrap(), lean.clone());
        let verify = |doc: &CadDocument| {
            let Some(EntityType::Polyline2D(polyline)) = doc.get_entity(owner) else {
                panic!("missing polyline {owner}");
            };
            assert_eq!(polyline.seqend_handle, Some(marker));
            assert_eq!(polyline.vertices[0].handle, children[0]);
            for (data, value) in [
                (polyline.vertices[0].subentity.as_deref(), 41),
                (polyline.seqend_data.as_deref(), 40),
            ] {
                let data = &data.unwrap().extended_data;
                assert!(data.raw_dwg_eed.is_empty(), "{value}: read was not lean");
                assert_eq!(
                    data.get_record(CHILD_APP).unwrap().values,
                    [XDataValue::Integer16(value)]
                );
            }
        };
        verify(&doc);
        assert!(
            !doc.has_version_locked_data(DxfVersion::AC1015),
            "decoded vertex and SEQEND data must not lock the source format"
        );
        doc.version = DxfVersion::AC1015;
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        assert!(bytes.starts_with(b"AC1015"));
        verify(&read(&bytes, lean));
    }
}
