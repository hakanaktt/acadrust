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
                    EntityType::Polyline2D(owner)
                });
            }

            #[test]
            fn keeps_empty_3d_end_handle() {
                check_empty_owner_marker(DxfVersion::$version, |marker| {
                    let mut owner = Polyline3D::new();
                    owner.seqend_handle = Some(marker);
                    EntityType::Polyline3D(owner)
                });
            }

            #[test]
            fn keeps_empty_polyface_end_handle() {
                check_empty_owner_marker(DxfVersion::$version, |marker| {
                    let mut owner = PolyfaceMesh::new();
                    owner.seqend_handle = Some(marker);
                    EntityType::PolyfaceMesh(owner)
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
                EntityType::Polyline3D(p)
            } else {
                let mut p = Polyline2D::new();
                let mut v = Vertex2D::new(Vector3::ZERO);
                v.handle = vertex;
                v.subentity = Some(vertex_data);
                p.add_vertex(v);
                p.seqend_handle = Some(end);
                p.seqend_data = Some(end_data);
                EntityType::Polyline2D(p)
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
            EntityType::Polyline2D(Polyline2D::new()),
            EntityType::Polyline3D(Polyline3D::new()),
            EntityType::PolyfaceMesh(PolyfaceMesh::new()),
            EntityType::PolygonMesh(PolygonMeshEntity::new()),
            EntityType::Insert(Insert::new("EMPTY_SEQUENCE_BLOCK", Vector3::ZERO)),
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
                EntityType::Polyline2D(p)
            }),
            ("3D vertex", |data| {
                let mut p = Polyline3D::new();
                let mut v = Vertex3DPolyline::new(Vector3::ZERO);
                v.subentity = Some(data);
                p.vertices.push(v);
                EntityType::Polyline3D(p)
            }),
            ("2D SEQEND", |data| {
                let mut p = Polyline2D::new();
                p.seqend_data = Some(data);
                EntityType::Polyline2D(p)
            }),
            ("3D SEQEND", |data| {
                let mut p = Polyline3D::new();
                p.seqend_data = Some(data);
                EntityType::Polyline3D(p)
            }),
            ("INSERT SEQEND", |data| {
                let mut p = Insert::new("*Model_Space", Vector3::ZERO);
                p.seqend_data = Some(data);
                EntityType::Insert(p)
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
