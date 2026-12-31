//! A caller changes the order of `BlockRecord::entity_handles` and saves a DWG.
//! The file has to list the block's entities in that order: in the block header
//! from AC1018 on, by the header's first and last and the entities' links in
//! AC1015.

use acadrust::entities::Line;
use acadrust::io::dwg::dwg_stream_readers::handle_reader::read_handles;
use acadrust::io::dwg::dwg_stream_readers::object_reader::common::{OBJ_BLOCK_HEADER, OBJ_LINE};
use acadrust::io::dwg::dwg_stream_readers::object_reader::tables::read_block_header;
use acadrust::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
use acadrust::io::dwg::DwgVersion;
use acadrust::tables::BlockRecord;
use acadrust::{
    CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter, EntityType, Handle,
};
use std::io::Cursor;

const NAME: &str = "Four lines";
const VERSIONS: [DxfVersion; 6] = [
    DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1021,
    DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032,
];

/// The orders in which the block lists its lines before the edit: that of
/// their handles, and another one.
const ORDERS: [[usize; 4]; 2] = [[0, 1, 2, 3], [2, 0, 3, 1]];

fn read(file: &[u8]) -> CadDocument {
    DwgReader::from_stream(Cursor::new(file)).read().unwrap()
}

fn source(version: DxfVersion, order: [usize; 4]) -> (Vec<u8>, Handle, Vec<Handle>) {
    let mut doc = CadDocument::with_version(version);
    let mut block = BlockRecord::new(NAME);
    block.handle = doc.allocate_handle();
    block.block_entity_handle = doc.allocate_handle();
    block.block_end_handle = doc.allocate_handle();
    let owner = block.handle;
    doc.block_records.add(block).unwrap();
    let ids = [0.0, 1.0, 2.0, 3.0].map(|x| {
        let mut line = Line::from_coords(x, 0.0, 0.0, x, 1.0, 0.0);
        line.common.owner_handle = owner;
        doc.add_entity(EntityType::Line(line)).unwrap()
    });
    let order = order.map(|i| ids[i]).to_vec();
    doc.block_records.get_mut(NAME).unwrap().entity_handles.clone_from(&order);
    (DwgWriter::write_to_vec(&doc).unwrap(), owner, order)
}

// Inspect the file independently of the document builder's block ordering.
fn stored_order(file: &[u8], version: DxfVersion, block: Handle, want: &[Handle]) -> bool {
    let mut reader = DwgReader::from_stream(Cursor::new(file));
    let info = reader.read_file_header().unwrap();
    let mut handles = read_handles(&reader.get_section_buffer("AcDb:Handles", &info).unwrap()).unwrap();
    #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
    for offset in handles.values_mut() {
        *offset -= info.objects_base_offset;
    }
    let data = reader.get_section_buffer("AcDb:AcDbObjects", &info).unwrap();
    let records = DwgObjectReader::new(data, version, handles).unwrap();
    let record = |id: Handle| records.read_record_at(records.offset_for(id.value()).unwrap() as usize).unwrap();
    let (kind, mut bits) = record(block);
    assert_eq!(kind, OBJ_BLOCK_HEADER);
    records.read_common_non_entity_data(&mut bits, kind);
    let header = read_block_header(&mut bits, DwgVersion::from_dxf_version(version).unwrap());
    if version != DxfVersion::AC1015 {
        let actual: Vec<_> = header.entity_handles.into_iter().map(Handle::new).collect();
        println!("{version:?}: header lists {actual:X?}; expected {want:X?}");
        return actual == want;
    }
    let endpoints = (header.first_entity_handle.unwrap(), header.last_entity_handle.unwrap());
    let expected = (want[0].value(), want[want.len() - 1].value());
    println!("{version:?}: header first/last {endpoints:X?}; expected {expected:X?}");
    let mut links_match = true;
    for (i, &id) in want.iter().enumerate() {
        let (kind, mut bits) = record(id);
        assert_eq!(kind, OBJ_LINE);
        let common = records.read_common_entity_data(&mut bits, kind);
        let value = id.value();
        let previous = common.prev_entity_handle.unwrap_or(value - 1);
        let next = common.next_entity_handle.unwrap_or(value + 1);
        let expected_previous = i.checked_sub(1).map_or(0, |p| want[p].value());
        let expected_next = want.get(i + 1).map_or(0, |h| h.value());
        println!("  line {value:X}: prev/next ({previous:X}, {next:X}); expected ({expected_previous:X}, {expected_next:X})");
        links_match &= (previous, next) == (expected_previous, expected_next);
    }
    endpoints == expected && links_match
}

fn listed(doc: &CadDocument) -> &[Handle] {
    &doc.block_records.get(NAME).unwrap().entity_handles
}

fn members(doc: &mut CadDocument) -> &mut Vec<Handle> {
    &mut doc.block_records.get_mut(NAME).unwrap().entity_handles
}

/// Edits the block as read from a DWG and saves it again, from both orders.
fn check(versions: &[DxfVersion], edit: impl Fn(&mut CadDocument)) {
    let mut wrong = Vec::new();
    for order in ORDERS {
        for &version in versions {
            let (file, owner, old) = source(version, order);
            println!("\n{version:?}: the source");
            assert!(stored_order(&file, version, owner, &old), "source {version:?}");
            let mut doc = read(&file);
            assert_eq!(listed(&doc), old);
            edit(&mut doc);
            let want = listed(&doc);
            let saved = DwgWriter::write_to_vec(&doc).unwrap();
            println!("{version:?}: after the edit");
            let is_stored = stored_order(&saved, version, owner, want);
            let back = read(&saved);
            let actual = listed(&back);
            println!("{version:?}: before the edit {old:X?}; wanted {want:X?}; read back {actual:X?}");
            if !is_stored || actual != want {
                wrong.push((version, order));
            }
        }
    }
    assert!(wrong.is_empty(), "successful writes did not keep block order: {wrong:?}");
}

#[test]
fn exchanging_the_first_and_the_last_changes_the_saved_order() {
    check(&VERSIONS, |doc| members(doc).swap(0, 3));
}

#[test]
fn exchanging_the_middle_two_changes_the_saved_order_from_ac1018_on() {
    check(&VERSIONS[1..], |doc| members(doc).swap(1, 2));
}

/// Passes: the first and the last stay, and the links follow the list.
#[test]
fn exchanging_the_middle_two_changes_the_saved_order_in_ac1015() {
    check(&VERSIONS[..1], |doc| members(doc).swap(1, 2));
}

#[test]
fn removing_and_reinserting_a_member_moves_it_to_the_end() {
    check(&VERSIONS, |doc| {
        let mut expected = listed(doc).to_vec();
        expected.rotate_left(1);
        let handle = expected[3];
        let line = doc.remove_entity(handle).unwrap();
        assert_eq!(doc.add_entity(line).unwrap(), handle);
        assert_eq!(listed(doc), expected);
    });
}

/// Passes: a DXF has the caller's order.
#[test]
fn a_dxf_keeps_the_new_order() {
    for order in ORDERS {
        for version in VERSIONS {
            let mut doc = read(&source(version, order).0);
            members(&mut doc).swap(0, 3);
            members(&mut doc).swap(1, 2);
            let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
            let back = DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap();
            assert_eq!(listed(&back), listed(&doc), "{version:?}");
        }
    }
}

#[test]
fn an_unchanged_block_keeps_its_order() {
    check(&VERSIONS, |_| {});
}
