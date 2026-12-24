use super::*;
use crate::io::dwg::dwg_document_builder::DwgDocumentBuilder;
use crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
use crate::tables::BlockRecord;
use crate::{CadDocument, DxfVersion};
use std::collections::HashMap;

fn records(doc: &CadDocument) -> (Vec<u8>, HashMap<u64, i64>) {
    let (data, offsets, _, _) = DwgObjectWriter::new(doc).unwrap().write();
    (
        data,
        offsets
            .into_iter()
            .map(|(h, o)| (h, i64::from(o)))
            .collect(),
    )
}

// Replace individual records in the input object map. The public compound
// model cannot express separate graphic attributes on its child records.
fn fixture(insert: bool) -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let end = doc.allocate_handle();
    let vertex = doc.allocate_handle();
    let owner = if insert {
        let mut block = BlockRecord::new("Symbol");
        block.handle = doc.allocate_handle();
        doc.block_records.add(block).unwrap();
        let mut symbol = Insert::new("Symbol", Vector3::ZERO);
        symbol.seqend_handle = Some(end);
        symbol.attributes.push(AttributeEntity::simple("ID", "A"));
        doc.add_entity(EntityType::Insert(symbol)).unwrap()
    } else {
        let mut path = Polyline2D::new();
        let mut first = Vertex2D::new(Vector3::ZERO);
        first.handle = vertex;
        path.add_vertex(first);
        path.add_vertex(Vertex2D::new(Vector3::new(1., 2., 0.)));
        path.seqend_handle = Some(end);
        doc.add_entity(EntityType::Polyline2D(path)).unwrap()
    };
    let (mut bytes, mut offsets) = records(&doc);
    let mut child = DwgObjectWriter::new(&doc).unwrap();
    let mut header = EntityCommon::new();
    header.owner_handle = owner;
    header.handle = end;
    header.invisible = true;
    header.linetype_scale = 0.1;
    header.color = Color::Index(251);
    child.entity_preamble(common::OBJ_SEQEND, &header);
    child.register_object(end);
    if !insert {
        header.handle = vertex;
        header.linetype_scale = 0.2;
        header.color = Color::ByLayer;
        child.entity_preamble(common::OBJ_VERTEX_2D, &header);
        child.writer.write_byte(0);
        child.writer.write_3bit_double(Vector3::ZERO);
        child.writer.write_bit_double(0.); // start width
        child.writer.write_bit_double(0.); // end width
        child.writer.write_bit_double(0.); // bulge
        child.writer.write_bit_long(0); // vertex id
        child.writer.write_bit_double(0.); // tangent
        child.register_object(vertex);
    }
    for &(h, offset) in child.handle_map() {
        offsets.insert(h, bytes.len() as i64 + i64::from(offset));
    }
    bytes.extend_from_slice(child.output());
    let objects = DwgObjectReader::new(bytes, doc.version, offsets).unwrap();
    let mut read = CadDocument::with_version(doc.version);
    read.dwg_source_version = Some(doc.version);
    let result = DwgDocumentBuilder::new(objects).build_with_stats(&mut read);
    assert_eq!(result.skipped_records, 0);
    (read, owner, end)
}

fn graphics(doc: &CadDocument, handle: Handle) -> (u64, bool, f64, Color) {
    let (bytes, offsets) = records(doc);
    let pos = offsets[&handle.value()];
    let raw = DwgObjectReader::new(bytes, doc.version, offsets).unwrap();
    let (kind, mut bits) = raw.read_record_at(pos as usize).unwrap();
    let header = raw.read_common_entity_data(&mut bits, kind);
    assert_eq!(header.common.handle, handle.value());
    (
        header.owner_handle,
        header.invisible,
        header.linetype_scale,
        header.color,
    )
}

#[test]
fn vertex_graphics_are_independent_of_parent_and_sibling() {
    let (doc, owner, _) = fixture(false);
    let EntityType::Polyline2D(path) = doc.get_entity(owner).unwrap() else {
        panic!()
    };
    assert!(!path.common.invisible);
    assert_eq!(path.vertices.len(), 2);
    assert_eq!(
        graphics(&doc, path.vertices[1].handle),
        (owner.value(), false, 1., Color::ByLayer)
    );
    assert_eq!(
        graphics(&doc, path.vertices[0].handle),
        (owner.value(), true, 0.2, Color::ByLayer)
    );
}

#[test]
fn polyline_end_has_its_own_graphics() {
    let (doc, owner, end) = fixture(false);
    assert_eq!(
        graphics(&doc, end),
        (owner.value(), true, 0.1, Color::Index(251))
    );
}

#[test]
fn insert_end_has_its_own_graphics() {
    let (doc, owner, end) = fixture(true);
    assert_eq!(
        graphics(&doc, end),
        (owner.value(), true, 0.1, Color::Index(251))
    );
}

#[test]
fn reused_marker_on_a_different_owner_gets_no_stale_graphics() {
    let (mut doc, owner, end) = fixture(false);
    let EntityType::Polyline2D(path) = doc.get_entity_mut(owner).unwrap() else {
        panic!()
    };
    path.seqend_handle = None;
    let mut other = Polyline2D::new();
    other.add_vertex(Vertex2D::new(Vector3::ZERO));
    other.add_vertex(Vertex2D::new(Vector3::new(3., 4., 0.)));
    other.seqend_handle = Some(end);
    other.common.color = Color::Index(3);
    let new_owner = doc.add_entity(EntityType::Polyline2D(other)).unwrap();
    assert_eq!(
        graphics(&doc, end),
        (new_owner.value(), false, 1., Color::Index(3))
    );
}
