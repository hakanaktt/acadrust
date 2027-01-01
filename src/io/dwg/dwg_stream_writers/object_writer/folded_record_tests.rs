use super::*;
use crate::io::dwg::dwg_document_builder::DwgDocumentBuilder;
use crate::io::dwg::dwg_stream_readers::object_reader::{DwgObjectReader, EntityCommonData};
use crate::tables::BlockRecord;
use crate::{CadDocument, DwgReader, DwgWriter, DxfVersion};
use std::collections::HashMap;
use std::io::Cursor;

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

fn read_header(doc: &CadDocument, handle: Handle) -> EntityCommonData {
    let (bytes, offsets) = records(doc);
    let pos = offsets[&handle.value()];
    let raw = DwgObjectReader::new(bytes, doc.version, offsets).unwrap();
    let (kind, mut bits) = raw.read_record_at(pos as usize).unwrap();
    let header = raw.read_common_entity_data(&mut bits, kind);
    assert_eq!(header.common.handle, handle.value());
    header
}

fn fixture_2d(insert: bool) -> (CadDocument, Handle, Handle) {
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
        doc.add_entity(EntityType::Insert(Box::new(symbol))).unwrap()
    } else {
        let mut path = Polyline2D::new();
        let mut first = Vertex2D::new(Vector3::ZERO);
        first.handle = vertex;
        path.add_vertex(first);
        path.add_vertex(Vertex2D::new(Vector3::new(1., 2., 0.)));
        path.seqend_handle = Some(end);
        doc.add_entity(EntityType::Polyline2D(Box::new(path))).unwrap()
    };
    let (mut bytes, mut offsets) = records(&doc);
    let mut child = DwgObjectWriter::new(&doc).unwrap();
    let mut header = EntityCommon::new();
    header.owner_handle = owner;
    header.handle = end;
    header.invisible = true;
    header.linetype_scale = 0.1;
    header.color = Color::Index(251);
    header.linetype = "Continuous".into();
    header.line_weight = LineWeight::W0_25;
    child.entity_preamble(common::OBJ_SEQEND, &header);
    child.register_object(end);
    if !insert {
        header.handle = vertex;
        header.linetype_scale = 0.2;
        header.color = Color::ByLayer;
        header.linetype = "ByLayer".into();
        header.line_weight = LineWeight::ByLayer;
        child.entity_preamble(common::OBJ_VERTEX_2D, &header);
        child.writer.write_byte(0);
        child.writer.write_3bit_double(Vector3::ZERO);
        for _ in 0..3 {
            child.writer.write_bit_double(0.);
        }
        child.writer.write_bit_long(0);
        child.writer.write_bit_double(0.);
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

fn fixture_3d() -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let end = doc.allocate_handle();
    let vertex = doc.allocate_handle();
    let mut path = Polyline3D::from_points(vec![Vector3::ZERO, Vector3::UNIT_X]);
    path.vertices[0].handle = vertex;
    path.seqend_handle = Some(end);
    let owner = doc.add_entity(EntityType::Polyline3D(Box::new(path))).unwrap();
    let (mut bytes, mut offsets) = records(&doc);
    let mut child = DwgObjectWriter::new(&doc).unwrap();
    let mut header = EntityCommon::new();
    header.owner_handle = owner;
    header.handle = end;
    header.linetype = "Continuous".into();
    header.line_weight = LineWeight::W0_25;
    child.entity_preamble(common::OBJ_SEQEND, &header);
    child.register_object(end);

    header.handle = vertex;
    header.linetype = "ByLayer".into();
    header.line_weight = LineWeight::Value(5);
    child.entity_preamble(common::OBJ_VERTEX_3D, &header);
    child.writer.write_byte(32);
    child.writer.write_3bit_double(Vector3::ZERO);
    child.register_object(vertex);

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

#[test]
fn parent_color_edit_propagates_to_children_that_merely_repeated_the_parent() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut poly2d = Polyline2D::new();
    poly2d.common.color = Color::Index(1);
    poly2d.add_vertex(Vertex2D::new(Vector3::ZERO));
    poly2d.add_vertex(Vertex2D::new(Vector3::UNIT_X));
    let id_2d = doc.add_entity(EntityType::Polyline2D(Box::new(poly2d))).unwrap();

    let mut poly3d = Polyline3D::from_points(vec![Vector3::ZERO, Vector3::UNIT_Y]);
    poly3d.common.color = Color::Index(1);
    let id_3d = doc.add_entity(EntityType::Polyline3D(Box::new(poly3d))).unwrap();

    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let mut read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert!(
        read.folded_records.is_empty(),
        "children repeating parent defaults should not populate folded_records"
    );

    read.get_entity_mut(id_2d).unwrap().common_mut().color = Color::Index(3);
    read.get_entity_mut(id_3d).unwrap().common_mut().color = Color::Index(3);

    let EntityType::Polyline2D(p2) = read.get_entity(id_2d).unwrap() else {
        panic!()
    };
    for h in [p2.vertices[0].handle, p2.vertices[1].handle, p2.seqend_handle.unwrap()] {
        assert_eq!(read_header(&read, h).color, Color::Index(3));
    }

    let EntityType::Polyline3D(p3) = read.get_entity(id_3d).unwrap() else {
        panic!()
    };
    for h in [p3.vertices[0].handle, p3.vertices[1].handle, p3.seqend_handle.unwrap()] {
        assert_eq!(read_header(&read, h).color, Color::Index(3));
    }
}

#[test]
fn vertex_graphics_are_independent_of_parent_and_sibling() {
    let (doc, owner, _) = fixture_2d(false);
    let EntityType::Polyline2D(path) = doc.get_entity(owner).unwrap() else {
        panic!()
    };
    assert!(!path.common.invisible);
    assert!(!doc.folded_records.contains_key(&path.vertices[1].handle));

    let sibling = read_header(&doc, path.vertices[1].handle);
    assert_eq!(
        (sibling.owner_handle, sibling.invisible, sibling.linetype_scale, sibling.color),
        (owner.value(), false, 1.0, Color::ByLayer)
    );
    let overridden = read_header(&doc, path.vertices[0].handle);
    assert_eq!(
        (
            overridden.owner_handle,
            overridden.invisible,
            overridden.linetype_scale,
            overridden.color,
        ),
        (owner.value(), true, 0.2, Color::ByLayer)
    );
}

#[test]
fn sequence_ends_keep_their_independent_graphics_weight_and_linetype() {
    for insert in [false, true] {
        let (doc, owner, end) = fixture_2d(insert);
        let h = read_header(&doc, end);
        assert_eq!(h.owner_handle, owner.value());
        assert!(h.invisible);
        assert_eq!(h.linetype_scale, 0.1);
        assert_eq!(h.color, Color::Index(251));
        assert_eq!(LineWeight::from_dwg_index(h.line_weight), LineWeight::W0_25);
        assert_eq!(h.linetype_flags, 2); // Continuous
    }
}

#[test]
fn independent_3d_vertex_weight_and_sequence_end_stroke_do_not_spread() {
    let (doc, owner, end) = fixture_3d();
    let EntityType::Polyline3D(path) = doc.get_entity(owner).unwrap() else {
        panic!()
    };
    let v0 = read_header(&doc, path.vertices[0].handle);
    let v1 = read_header(&doc, path.vertices[1].handle);
    let seq = read_header(&doc, end);
    assert_eq!(LineWeight::from_dwg_index(v0.line_weight), LineWeight::Value(5));
    assert_eq!(LineWeight::from_dwg_index(v1.line_weight), LineWeight::ByLayer);
    assert_eq!(LineWeight::from_dwg_index(seq.line_weight), LineWeight::W0_25);
    assert_eq!(seq.linetype_flags, 2);
}

#[test]
fn reused_child_handles_do_not_transfer_overrides_between_owners() {
    let (mut doc, owner, end) = fixture_2d(false);
    let EntityType::Polyline2D(path) = doc.get_entity_mut(owner).unwrap() else {
        panic!()
    };
    let vertex = path.vertices[0].handle;
    path.vertices[0].handle = Handle::NULL;
    path.seqend_handle = None;

    let mut other = Polyline2D::new();
    other.common.color = Color::Index(3);
    other.add_vertex(Vertex2D::new(Vector3::ZERO));
    other.add_vertex(Vertex2D::new(Vector3::new(3., 4., 0.)));
    other.vertices[0].handle = vertex;
    other.seqend_handle = Some(end);
    let new_owner = doc.add_entity(EntityType::Polyline2D(Box::new(other))).unwrap();

    let v_header = read_header(&doc, vertex);
    assert_eq!(
        (v_header.owner_handle, v_header.invisible, v_header.linetype_scale, v_header.color),
        (new_owner.value(), false, 1.0, Color::Index(3))
    );
    let end_header = read_header(&doc, end);
    assert_eq!(
        (
            end_header.owner_handle,
            end_header.invisible,
            end_header.linetype_scale,
            end_header.color,
            end_header.linetype_flags,
        ),
        (new_owner.value(), false, 1.0, Color::Index(3), 0)
    );
}
