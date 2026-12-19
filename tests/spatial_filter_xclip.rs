//! SPATIAL_FILTER (XCLIP): what the record keeps through DXF and DWG.
//!
//! The filter is the `SPATIAL` entry of the `ACAD_FILTER` dictionary in the
//! extension dictionary of the block reference it clips. That dictionary is
//! its owner and its persistent reactor: the record names it twice, in its
//! `{ACAD_REACTORS` group and as its owner.
//!
//! The filter stores two 4x3 matrices. In the words of the DXF reference
//! for group 40: the first "is the inverse of the original block reference
//! (insert entity) transformation", the second "transforms points into the
//! coordinate system of the clip boundary". A boundary point therefore goes
//! into the block by the inverse of the second matrix and then the first.

use std::io::Cursor;

use acadrust::entities::{EntityType, Insert, Line};
use acadrust::objects::{Dictionary, ObjectType, SpatialFilter, XRecordEntry};
use acadrust::tables::{BlockRecord, TableEntry};
use acadrust::types::{DxfVersion, Matrix4, Vector2, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle};

const VERSIONS: [DxfVersion; 3] = [DxfVersion::AC1015, DxfVersion::AC1021, DxfVersion::AC1032];

/// A drawing with block `CLIPPED` inserted at (100, 50), turned 30 degrees
/// and scaled 2 by 3, and clipped; `edit` sets the filter up. Returns the
/// insert's handle.
fn clipped(version: DxfVersion, edit: impl FnOnce(&mut SpatialFilter)) -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(version);
    let mut record = BlockRecord::new("CLIPPED");
    let block = doc.allocate_handle();
    record.set_handle(block);
    doc.block_records.add(record).unwrap();
    let mut line = Line::from_points(Vector3::ZERO, Vector3::new(10.0, 0.0, 0.0));
    line.common.owner_handle = block;
    doc.add_entity(EntityType::Line(line)).unwrap();

    let mut insert = Insert::new("CLIPPED", Vector3::new(100.0, 50.0, 0.0));
    insert.rotation = 30.0_f64.to_radians();
    insert.set_x_scale(2.0);
    insert.set_y_scale(3.0);
    let insert = doc.add_entity(EntityType::Insert(insert)).unwrap();

    let extension = doc.ensure_extension_dictionary(insert);
    let mut filters = Dictionary::new();
    filters.handle = doc.allocate_handle();
    filters.owner = extension;
    let mut filter = SpatialFilter::new();
    filter.handle = doc.allocate_handle();
    filter.owner = filters.handle;
    edit(&mut filter);
    filters.add_entry("SPATIAL", filter.handle);
    let Some(ObjectType::Dictionary(extension)) = doc.objects.get_mut(&extension) else {
        panic!("the extension dictionary");
    };
    extension.add_entry("ACAD_FILTER", filters.handle);
    doc.add_object_reactor(filter.handle, filters.handle);
    doc.objects
        .insert(filter.handle, ObjectType::SpatialFilter(Box::new(filter)));
    doc.objects
        .insert(filters.handle, ObjectType::Dictionary(filters));
    (doc, insert)
}

/// A rectangular clip, which is all these tests need of the boundary.
fn rectangle(filter: &mut SpatialFilter) {
    filter.boundary_points = vec![Vector2::new(0.0, 0.0), Vector2::new(1.0, 1.0)];
}

fn dxf_text(doc: &CadDocument) -> String {
    String::from_utf8(DxfWriter::new(doc).write_to_vec().expect("dxf write")).expect("ASCII DXF")
}

fn read_dxf(text: &str) -> CadDocument {
    DxfReader::from_reader(Cursor::new(text.as_bytes().to_vec()))
        .expect("dxf open")
        .read()
        .expect("dxf read")
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    read_dxf(&dxf_text(doc))
}

fn filter_of(doc: &CadDocument) -> &SpatialFilter {
    doc.objects
        .values()
        .find_map(|object| match object {
            ObjectType::SpatialFilter(filter) => Some(&**filter),
            _ => None,
        })
        .expect("the filter")
}

/// The groups of a DXF text: code and value as written.
fn groups(text: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .chunks(2)
        .filter(|pair| pair.len() == 2)
        .map(|pair| {
            (
                pair[0].trim().parse().expect("a group code"),
                pair[1].to_string(),
            )
        })
        .collect()
}

/// Where the SPATIAL_FILTER record starts and ends in `groups`: from its
/// group 0 up to the next one.
fn filter_span(groups: &[(i32, String)]) -> std::ops::Range<usize> {
    let start = groups
        .iter()
        .position(|(code, value)| *code == 0 && value.trim() == "SPATIAL_FILTER")
        .expect("the filter record");
    let end = groups[start + 1..]
        .iter()
        .position(|(code, _)| *code == 0)
        .map_or(groups.len(), |next| start + 1 + next);
    start..end
}

/// The groups of the SPATIAL_FILTER record between its handle and its first
/// subclass marker: the reactors, the extension dictionary and the owner.
fn filter_head(text: &str) -> Vec<(i32, String)> {
    let groups = groups(text);
    groups[filter_span(&groups)]
        .iter()
        .skip_while(|(code, _)| *code != 5)
        .skip(1)
        .take_while(|(code, _)| *code != 100)
        .map(|(code, value)| (*code, value.trim().to_string()))
        .collect()
}

fn hex(handle: Handle) -> String {
    format!("{:X}", handle.value())
}

#[test]
fn the_filter_keeps_its_reactors_through_dxf() {
    for version in VERSIONS {
        let (doc, _) = clipped(version, rectangle);
        let listed_in = filter_of(&doc).owner;
        assert_eq!(doc.object_reactors(filter_of(&doc).handle), [listed_in]);
        let read = through_dxf(&doc);
        let filter = filter_of(&read);
        assert_eq!(filter.owner, listed_in, "{version:?}: owner");
        assert_eq!(
            read.object_reactors(filter.handle),
            [listed_in],
            "{version:?}: the reactors of the filter after DXF"
        );
    }
}

#[test]
fn the_dxf_writer_writes_the_reactors_of_the_filter() {
    for version in VERSIONS {
        let (doc, _) = clipped(version, rectangle);
        let listed_in = hex(filter_of(&doc).owner);
        assert_eq!(
            filter_head(&dxf_text(&doc)),
            [
                (102, "{ACAD_REACTORS".to_string()),
                (330, listed_in.clone()),
                (102, "}".to_string()),
                (330, listed_in),
            ],
            "{version:?}: the reactor group, then the owner"
        );
    }
}

#[test]
fn the_dxf_reader_keeps_the_reactors_of_the_filter() {
    // The record as another program writes it: a reactor group of two
    // handles, neither of them taken for the owner that follows.
    for version in VERSIONS {
        let (doc, insert) = clipped(version, rectangle);
        let listed_in = filter_of(&doc).owner;
        let mut groups = groups(&dxf_text(&doc));
        let record = filter_span(&groups);
        // Whatever reactor group the writer wrote makes room for this one.
        let handle = record.start
            + groups[record.clone()]
                .iter()
                .position(|(code, _)| *code == 5)
                .expect("the handle of the filter");
        let owner = record.start
            + groups[record]
                .iter()
                .rposition(|(code, _)| *code == 330)
                .expect("the owner of the filter");
        groups.splice(
            handle + 1..owner,
            [
                (102, "{ACAD_REACTORS".to_string()),
                (330, hex(insert)),
                (330, hex(listed_in)),
                (102, "}".to_string()),
            ],
        );
        let text: String = groups
            .iter()
            .map(|(code, value)| format!("{code:>3}\n{value}\n"))
            .collect();
        let read = read_dxf(&text);
        let filter = filter_of(&read);
        assert_eq!(filter.owner, listed_in, "{version:?}: owner");
        assert_eq!(
            read.object_reactors(filter.handle),
            [insert, listed_in],
            "{version:?}: the reactors read from the group"
        );
    }
}
fn through_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("dwg write");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("dwg read")
}

/// A way through a file and back.
type Reader = fn(&CadDocument) -> CadDocument;

const READERS: [(&str, Reader); 2] = [("DXF", through_dxf), ("DWG", through_dwg)];

#[test]
fn the_filter_keeps_its_reactors_through_dwg() {
    // DWG kept them before DXF did, in the same place.
    for version in VERSIONS {
        let (doc, _) = clipped(version, rectangle);
        let read = through_dwg(&doc);
        let filter = filter_of(&read);
        assert_eq!(
            read.object_reactors(filter.handle),
            [filter.owner],
            "{version:?}: the reactors of the filter after DWG"
        );
    }
}

#[test]
fn the_extension_dictionary_of_the_filter_is_kept_beside_its_reactors() {
    // A record in the filter's own extension dictionary, as an inverted
    // clip keeps one.
    for version in VERSIONS {
        let (mut doc, _) = clipped(version, rectangle);
        let filter = filter_of(&doc).handle;
        let listed_in = filter_of(&doc).owner;
        doc.ensure_xrecord(filter, "ACAD_XREC_ROUNDTRIP");
        doc.xrecord_mut(filter, "ACAD_XREC_ROUNDTRIP")
            .expect("the record")
            .entries
            .push(XRecordEntry::string(102, "ACAD_INVERTEDCLIP_ROUNDTRIP"));
        let extension = doc
            .extension_dictionary_handle(filter)
            .expect("the extension dictionary");
        // DXF: the reactors, then the extension dictionary, then the owner.
        assert_eq!(
            filter_head(&dxf_text(&doc)),
            [
                (102, "{ACAD_REACTORS".to_string()),
                (330, hex(listed_in)),
                (102, "}".to_string()),
                (102, "{ACAD_XDICTIONARY".to_string()),
                (360, hex(extension)),
                (102, "}".to_string()),
                (330, hex(listed_in)),
            ],
            "{version:?}"
        );
        for (name, read) in READERS {
            let read = read(&doc);
            let filter = filter_of(&read);
            let label = format!("{name} {version:?}");
            assert_eq!(filter.owner, listed_in, "{label}: owner");
            assert_eq!(
                read.object_reactors(filter.handle),
                [listed_in],
                "{label}: reactors"
            );
            let extension = read
                .extension_dictionary_handle(filter.handle)
                .unwrap_or_else(|| panic!("{label}: no extension dictionary"));
            let Some(ObjectType::Dictionary(extension)) = read.objects.get(&extension) else {
                panic!("{label}: the extension dictionary");
            };
            assert_eq!(extension.owner, filter.handle, "{label}");
            let record = read
                .xrecord(filter.handle, "ACAD_XREC_ROUNDTRIP")
                .unwrap_or_else(|| panic!("{label}: the record is lost"));
            assert_eq!(
                record.entries,
                [XRecordEntry::string(102, "ACAD_INVERTEDCLIP_ROUNDTRIP")],
                "{label}"
            );
        }
    }
}

/// The insert's transform: scale, turn, move.
fn placement() -> Matrix4 {
    Matrix4::translation(100.0, 50.0, 0.0)
        * Matrix4::rotation_z(30.0_f64.to_radians())
        * Matrix4::scaling(2.0, 3.0, 1.0)
}

/// The inverse of [`placement`]: move back, turn back, scale back.
fn placement_inverse() -> Matrix4 {
    Matrix4::scaling(0.5, 1.0 / 3.0, 1.0)
        * Matrix4::rotation_z(-(30.0_f64.to_radians()))
        * Matrix4::translation(-100.0, -50.0, 0.0)
}

/// The clip plane used here: the world moved by (5, 7, 0), so the two
/// matrices differ and neither is its own inverse.
fn world_to_clip_plane() -> Matrix4 {
    Matrix4::translation(-5.0, -7.0, 0.0)
}

/// The inverse of a matrix that only moves.
fn moved_back(matrix: &Matrix4) -> Matrix4 {
    Matrix4::translation(-matrix.m[0][3], -matrix.m[1][3], -matrix.m[2][3])
}

fn near(a: Vector3, b: Vector3) -> bool {
    (a - b).length() < 1e-9
}

#[test]
fn the_two_matrices_are_read_in_the_order_the_reference_gives() {
    let world_corners = [Vector2::new(101.0, 51.0), Vector2::new(108.0, 56.0)];
    for (name, read) in READERS {
        for version in [DxfVersion::AC1015, DxfVersion::AC1021, DxfVersion::AC1032] {
            let (doc, _) = clipped(version, |filter| {
                filter.inverse_block_transform = placement_inverse();
                filter.clip_bound_transform = world_to_clip_plane();
                filter.boundary_points = world_corners
                    .iter()
                    .map(|corner| {
                        let local = world_to_clip_plane()
                            .transform_point(Vector3::new(corner.x, corner.y, 0.0));
                        Vector2::new(local.x, local.y)
                    })
                    .collect();
                filter.front_clip = Some(4.0);
                filter.back_clip = Some(-2.5);
            });
            let read = read(&doc);
            let filter = filter_of(&read);
            let label = format!("{name} {version:?}");
            assert_eq!(filter.front_clip, Some(4.0), "{label}: front clip");
            assert_eq!(filter.back_clip, Some(-2.5), "{label}: back clip");
            // The clip lands where it was defined: a boundary point taken out
            // of the clip plane and into the block, then placed by the
            // insert, is the world point it was given as.
            let from_clip_plane = moved_back(&filter.clip_bound_transform);
            for (point, world) in filter.boundary_points.iter().zip(world_corners) {
                let in_block = filter.inverse_block_transform.transform_point(
                    from_clip_plane.transform_point(Vector3::new(point.x, point.y, 0.0)),
                );
                let placed = placement().transform_point(in_block);
                assert!(
                    near(placed, Vector3::new(world.x, world.y, 0.0)),
                    "{label}: {placed:?} is not {world:?}"
                );
            }
            // And not the other way round.
            assert!(
                near(
                    filter
                        .inverse_block_transform
                        .transform_point(Vector3::new(100.0, 50.0, 0.0)),
                    Vector3::ZERO
                ),
                "{label}: the first matrix takes the insertion point to the block origin"
            );
        }
    }
}

#[test]
fn dxf_writes_the_inverse_block_transform_first() {
    let (doc, _) = clipped(DxfVersion::AC1032, |filter| {
        filter.inverse_block_transform = Matrix4::translation(-100.0, -50.0, 0.0);
        filter.clip_bound_transform = world_to_clip_plane();
        filter.boundary_points = vec![Vector2::new(0.0, 0.0), Vector2::new(1.0, 1.0)];
    });
    let text = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap())
        .unwrap()
        .replace("\r\n", "\n");
    let (_, rest) = text
        .split_once("\n  0\nSPATIAL_FILTER\n")
        .expect("the filter");
    let record = rest.split("\n  0\n").next().unwrap_or(rest);
    let values: Vec<f64> = record
        .split('\n')
        .collect::<Vec<_>>()
        .chunks(2)
        .filter(|pair| pair.len() == 2 && pair[0].trim() == "40")
        .map(|pair| pair[1].trim().parse().unwrap())
        .collect();
    assert_eq!(values.len(), 24, "{record}");
    // Rows of three axis components and a translation, as AutoCAD writes.
    assert_eq!(&values[0..4], [1.0, 0.0, 0.0, -100.0]);
    assert_eq!(&values[4..8], [0.0, 1.0, 0.0, -50.0]);
    assert_eq!(&values[12..16], [1.0, 0.0, 0.0, -5.0]);
    assert_eq!(&values[16..20], [0.0, 1.0, 0.0, -7.0]);
}
