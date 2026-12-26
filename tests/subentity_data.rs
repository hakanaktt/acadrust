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
