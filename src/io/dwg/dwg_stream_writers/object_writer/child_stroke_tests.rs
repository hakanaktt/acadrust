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
        let mut path = Polyline3D::from_points(vec![Vector3::ZERO, Vector3::UNIT_X]);
        path.vertices[0].handle = vertex;
        path.seqend_handle = Some(end);
        doc.add_entity(EntityType::Polyline3D(path)).unwrap()
    };
    let (mut bytes, mut offsets) = records(&doc);
    let mut child = DwgObjectWriter::new(&doc).unwrap();
    let mut header = EntityCommon::new();
    header.owner_handle = owner;
    header.handle = end;
    header.linetype = "Continuous".into();
    header.line_weight = LineWeight::W0_25;
    child.entity_preamble(common::OBJ_SEQEND, &header);
    child.register_object(end);
    if !insert {
        header.handle = vertex;
        header.linetype = "ByLayer".into();
        header.line_weight = LineWeight::Value(5);
        child.entity_preamble(common::OBJ_VERTEX_3D, &header);
        child.writer.write_byte(32);
        child.writer.write_3bit_double(Vector3::ZERO);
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

fn stroke(doc: &CadDocument, handle: Handle) -> (LineWeight, u8) {
    let (bytes, offsets) = records(doc);
    let pos = offsets[&handle.value()];
    let raw = DwgObjectReader::new(bytes, doc.version, offsets).unwrap();
    let (kind, mut bits) = raw.read_record_at(pos as usize).unwrap();
    let header = raw.read_common_entity_data(&mut bits, kind);
    assert_eq!(header.common.handle, handle.value());
    (
        LineWeight::from_dwg_index(header.line_weight),
        header.linetype_flags,
    )
}

#[test]
fn independent_vertex_weight_does_not_spread_to_siblings() {
    let (doc, owner, _) = fixture(false);
    let EntityType::Polyline3D(path) = doc.get_entity(owner).unwrap() else {
        panic!()
    };
    assert_eq!(
        stroke(&doc, path.vertices[1].handle),
        (LineWeight::ByLayer, 0)
    );
    assert_eq!(
        stroke(&doc, path.vertices[0].handle),
        (LineWeight::Value(5), 0)
    );
}

#[test]
fn insert_and_3d_polyline_keep_their_sequence_end_strokes() {
    for insert in [true, false] {
        let (doc, _, end) = fixture(insert);
        assert_eq!(stroke(&doc, end), (LineWeight::W0_25, 2));
    }
}

#[test]
fn reusing_an_end_on_a_different_owner_does_not_copy_the_stroke() {
    let (mut doc, owner, end) = fixture(false);
    let EntityType::Polyline3D(path) = doc.get_entity_mut(owner).unwrap() else {
        panic!()
    };
    path.seqend_handle = None;
    let mut other = Polyline3D::from_points(vec![Vector3::ZERO, Vector3::UNIT_Y]);
    other.seqend_handle = Some(end);
    doc.add_entity(EntityType::Polyline3D(other)).unwrap();
    assert_eq!(stroke(&doc, end), (LineWeight::ByLayer, 0));
}
